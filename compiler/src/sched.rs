//! Tasks for the interpreter (`std.task`).
//!
//! Each task runs on its own thread, but a baton lets exactly one task run at
//! a time: a task holds the turn until it waits (join, receive, yield, the end
//! of a scope) or finishes, then hands it to the next ready task in FIFO
//! order. Values, whose reference counts are not atomic, are therefore never
//! touched by two threads at once, and runs are deterministic.
//!
//! When no task is ready but some wait, the program is deadlocked; the main
//! task receives the error. Threads of tasks that can never run again stay
//! parked until the process ends.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use crate::interp::{Trap, Val};

/// Moves a value between threads. Sound because only the task holding the
/// turn touches values.
pub struct Unsync<T>(pub T);
unsafe impl<T> Send for Unsync<T> {}

#[derive(Clone, Copy, PartialEq)]
enum Wait {
    Join(usize),
    Recv(usize),
    Scope(usize),
    /// Any send or close on any channel.
    Activity,
}

struct Task {
    done: bool,
    result: Option<Result<Unsync<Val>, Trap>>,
    joined: bool,
    waiting: Option<Wait>,
}

struct Chan {
    queue: VecDeque<Unsync<Val>>,
    closed: bool,
}

struct State {
    current: usize,
    ready: VecDeque<usize>,
    tasks: Vec<Task>,
    chans: Vec<Chan>,
    scopes: Vec<Vec<usize>>,
    deadlock: bool,
}

pub struct Sched {
    state: Mutex<State>,
    turn: Condvar,
}

const DEADLOCK: &str = "deadlock: every task is waiting";

fn trap(msg: impl Into<String>) -> Trap {
    Trap { msg: msg.into(), trace: vec![] }
}

impl Sched {
    /// A scheduler whose only task, 0, is the caller.
    pub fn new() -> Arc<Sched> {
        let main = Task { done: false, result: None, joined: true, waiting: None };
        let state = State { current: 0, ready: VecDeque::new(), tasks: vec![main], chans: vec![], scopes: vec![], deadlock: false };
        Arc::new(Sched { state: Mutex::new(state), turn: Condvar::new() })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hands the turn to the next ready task and waits for it to come back to `me`
    /// (unless `me` has finished).
    fn switch<'a>(&'a self, mut st: MutexGuard<'a, State>, me: usize) -> Result<MutexGuard<'a, State>, Trap> {
        match st.ready.pop_front() {
            Some(next) => st.current = next,
            None => {
                st.deadlock = true;
                st.current = 0;
            }
        }
        self.turn.notify_all();
        if st.tasks[me].done {
            return Ok(st);
        }
        loop {
            if me == 0 && st.deadlock {
                return Err(trap(DEADLOCK));
            }
            if st.current == me && !(me != 0 && st.deadlock) {
                return Ok(st);
            }
            st = self.turn.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Makes tasks waiting for `w` ready again.
    fn wake(st: &mut State, w: Wait) {
        for id in 0..st.tasks.len() {
            if st.tasks[id].waiting == Some(w) {
                st.tasks[id].waiting = None;
                st.ready.push_back(id);
            }
        }
    }

    /// Waits as `w` until `ready` holds.
    fn block_until<'a>(&'a self, mut st: MutexGuard<'a, State>, me: usize, w: Wait, ready: impl Fn(&State) -> bool) -> Result<MutexGuard<'a, State>, Trap> {
        while !ready(&st) {
            st.tasks[me].waiting = Some(w);
            st = self.switch(st, me)?;
        }
        Ok(st)
    }

    pub fn open_scope(&self) -> usize {
        let mut st = self.lock();
        st.scopes.push(vec![]);
        st.scopes.len() - 1
    }

    /// Waits for every task of `scope`; the first failure nobody joined is returned.
    pub fn close_scope(&self, me: usize, scope: usize) -> Result<(), Trap> {
        let st = self.lock();
        let mut st = self.block_until(st, me, Wait::Scope(scope), |st| st.scopes[scope].iter().all(|&t| st.tasks[t].done))?;
        for t in st.scopes[scope].clone() {
            let task = &mut st.tasks[t];
            if !task.joined && matches!(task.result, Some(Err(_))) {
                task.joined = true;
                if let Some(Err(e)) = task.result.take() {
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Starts a task that runs `body` (given its id) when its turn comes.
    pub fn spawn(self: &Arc<Self>, scope: usize, body: Unsync<Box<dyn FnOnce(usize) -> Result<Val, Trap>>>) -> usize {
        let id = {
            let mut st = self.lock();
            st.tasks.push(Task { done: false, result: None, joined: false, waiting: None });
            let id = st.tasks.len() - 1;
            st.scopes[scope].push(id);
            st.ready.push_back(id);
            id
        };
        let sched = Arc::clone(self);
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || {
                let body = body;
                {
                    let mut st = sched.lock();
                    while st.current != id || st.deadlock {
                        st = sched.turn.wait(st).unwrap_or_else(|e| e.into_inner());
                    }
                }
                let result = (body.0)(id);
                let mut st = sched.lock();
                st.tasks[id].done = true;
                st.tasks[id].result = Some(result.map(Unsync));
                Sched::wake(&mut st, Wait::Join(id));
                let scopes: Vec<usize> = (0..st.scopes.len()).filter(|&s| st.scopes[s].contains(&id)).collect();
                for s in scopes {
                    Sched::wake(&mut st, Wait::Scope(s));
                }
                drop(sched.switch(st, id));
            })
            .expect("start a task thread");
        id
    }

    /// Waits for task `id` and takes its result.
    pub fn join(&self, me: usize, id: usize) -> Result<Val, Trap> {
        let st = self.lock();
        let mut st = self.block_until(st, me, Wait::Join(id), |st| st.tasks[id].done)?;
        st.tasks[id].joined = true;
        match st.tasks[id].result.take() {
            Some(Ok(v)) => Ok(v.0),
            Some(Err(e)) => Err(e),
            None => Err(trap("a task was joined twice")),
        }
    }

    pub fn channel(&self) -> usize {
        let mut st = self.lock();
        st.chans.push(Chan { queue: VecDeque::new(), closed: false });
        st.chans.len() - 1
    }

    pub fn send(&self, ch: usize, v: Val) -> Result<(), Trap> {
        let mut st = self.lock();
        if st.chans[ch].closed {
            return Err(trap("send on a closed channel"));
        }
        st.chans[ch].queue.push_back(Unsync(v));
        Sched::wake(&mut st, Wait::Recv(ch));
        Sched::wake(&mut st, Wait::Activity);
        Ok(())
    }

    /// Waits for a value (true) or for the channel to be closed and empty (false).
    pub fn recv_wait(&self, me: usize, ch: usize) -> Result<bool, Trap> {
        let st = self.lock();
        let st = self.block_until(st, me, Wait::Recv(ch), |st| !st.chans[ch].queue.is_empty() || st.chans[ch].closed)?;
        Ok(!st.chans[ch].queue.is_empty())
    }

    /// The next value of a channel that has one.
    pub fn take(&self, ch: usize) -> Result<Val, Trap> {
        self.lock().chans[ch].queue.pop_front().map(|v| v.0).ok_or_else(|| trap("take from an empty channel"))
    }

    pub fn close(&self, ch: usize) {
        let mut st = self.lock();
        st.chans[ch].closed = true;
        Sched::wake(&mut st, Wait::Recv(ch));
        Sched::wake(&mut st, Wait::Activity);
    }

    /// 1 when the channel has a value, 2 when open and empty, 0 when closed and empty.
    pub fn ready(&self, ch: usize) -> i64 {
        let st = self.lock();
        if !st.chans[ch].queue.is_empty() {
            1
        } else if st.chans[ch].closed {
            0
        } else {
            2
        }
    }

    /// Waits until a channel sees a send or a close.
    pub fn wait_activity(&self, me: usize) -> Result<(), Trap> {
        let mut st = self.lock();
        st.tasks[me].waiting = Some(Wait::Activity);
        self.switch(st, me).map(|_| ())
    }

    pub fn yield_now(&self, me: usize) -> Result<(), Trap> {
        let mut st = self.lock();
        if st.ready.is_empty() {
            return Ok(());
        }
        st.ready.push_back(me);
        self.switch(st, me).map(|_| ())
    }
}
