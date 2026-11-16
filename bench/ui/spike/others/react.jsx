//// 01_counter
function App() {
  const [n, setN] = useState(0);
  return (
    <div>
      <p>Count: {n}</p>
      <button onClick={() => setN(n + 1)}>+</button>
      <button onClick={() => setN(n - 1)} disabled={n === 0}>-</button>
    </div>
  );
}
//// 02_toggle
function App() {
  const [on, setOn] = useState(false);
  return (
    <div>
      <label>
        <input type="checkbox" checked={on} onChange={(e) => setOn(e.target.checked)} />
        Notifications
      </label>
      <p>{on ? "Notifications are on" : "Notifications are off"}</p>
    </div>
  );
}
//// 03_todo
function App() {
  const [todos, setTodos] = useState([]);
  const [draft, setDraft] = useState("");
  const add = () => {
    setTodos([...todos, { text: draft.trim(), done: false }]);
    setDraft("");
  };
  return (
    <div>
      <input aria-label="New todo" value={draft} onChange={(e) => setDraft(e.target.value)} />
      <button onClick={add} disabled={draft.trim() === ""}>Add</button>
      <ul>
        {todos.map((t) => (
          <li key={t.text}>
            <input
              type="checkbox"
              aria-label={"Done: " + t.text}
              checked={t.done}
              onChange={(e) => setTodos(todos.map((x) => (x === t ? { ...x, done: e.target.checked } : x)))}
            />
            <button onClick={() => setTodos(todos.filter((x) => x !== t))}>Remove: {t.text}</button>
          </li>
        ))}
      </ul>
      <p>{todos.filter((t) => !t.done).length} left</p>
    </div>
  );
}
//// 04_validate
function App() {
  const [name, setName] = useState("");
  const verdict =
    name === "" ? "Enter a username" : name.length < 3 ? "Too short" : name.includes(" ") ? "No spaces" : "OK";
  return (
    <div>
      <input aria-label="Username" value={name} onChange={(e) => setName(e.target.value)} />
      <p>{verdict}</p>
    </div>
  );
}
//// 05_shared
function Stepper({ label, value, set }) {
  return (
    <div>
      <span>{label}</span>
      <button onClick={() => set(value - 1)} disabled={value === 0}>-</button>
      <span>{value}</span>
      <button onClick={() => set(value + 1)} disabled={value === 9}>+</button>
    </div>
  );
}

function App() {
  const [a, setA] = useState(0);
  const [b, setB] = useState(0);
  return (
    <div>
      <Stepper label="Apples" value={a} set={setA} />
      <Stepper label="Pears" value={b} set={setB} />
      <p>Total: {a + b}</p>
      <button onClick={() => { setA(0); setB(0); }} disabled={a + b === 0}>Reset</button>
    </div>
  );
}
//// 06_temperature
function App() {
  const [c, setC] = useState("0");
  const [f, setF] = useState("32");
  const whole = (s) => /^-?\d+$/.test(s);
  return (
    <div>
      <input
        aria-label="Celsius"
        value={c}
        onChange={(e) => {
          setC(e.target.value);
          if (whole(e.target.value)) setF(String(Math.trunc((Number(e.target.value) * 9) / 5) + 32));
        }}
      />
      <input
        aria-label="Fahrenheit"
        value={f}
        onChange={(e) => {
          setF(e.target.value);
          if (whole(e.target.value)) setC(String(Math.trunc(((Number(e.target.value) - 32) * 5) / 9)));
        }}
      />
    </div>
  );
}
//// 07_filter
const ALL = ["Apple", "Banana", "Cherry", "Grape", "Mango"];

function App() {
  const [q, setQ] = useState("");
  const shown = ALL.filter((s) => s.toLowerCase().includes(q.toLowerCase()));
  return (
    <div>
      <input aria-label="Filter" value={q} onChange={(e) => setQ(e.target.value)} />
      <p>{shown.length} shown</p>
      <ul>
        {shown.map((s) => (
          <li key={s}>{s}</li>
        ))}
      </ul>
    </div>
  );
}
//// 08_form
function App() {
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [msg, setMsg] = useState("");
  const submit = () => {
    if (name.trim() === "") setMsg("Name required");
    else if (!email.includes("@")) setMsg("Invalid email");
    else {
      setMsg("Thanks, " + name.trim());
      setName("");
      setEmail("");
    }
  };
  return (
    <div>
      <input aria-label="Name" value={name} onChange={(e) => setName(e.target.value)} />
      <input aria-label="Email" value={email} onChange={(e) => setEmail(e.target.value)} />
      <button onClick={submit}>Submit</button>
      {msg && <p>{msg}</p>}
    </div>
  );
}
//// 09_navigation
function App() {
  const [who, setWho] = useState(null);
  if (who === null) {
    return (
      <div>
        <p>Contacts</p>
        {["Ada", "Grace", "Linus"].map((n) => (
          <button key={n} onClick={() => setWho(n)}>{n}</button>
        ))}
      </div>
    );
  }
  return (
    <div>
      <button onClick={() => setWho(null)}>Contacts</button>
      <img alt="Avatar" src="/avatar.png" />
      <p>Name: {who}</p>
    </div>
  );
}
//// 10_fetch
function App() {
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState({ kind: "loading" });
  useEffect(() => {
    let cancelled = false;
    setState({ kind: "loading" });
    fetch("/greeting")
      .then((r) => r.text())
      .then((text) => !cancelled && setState({ kind: "ready", text }))
      .catch((e) => !cancelled && setState({ kind: "failed", error: e.message }));
    return () => { cancelled = true; };
  }, [attempt]);
  if (state.kind === "loading") return <p>Loading...</p>;
  if (state.kind === "ready") return <p>Hello: {state.text}</p>;
  return (
    <div>
      <p>Failed: {state.error}</p>
      <button onClick={() => setAttempt(attempt + 1)}>Retry</button>
    </div>
  );
}
//// 11_stopwatch
function App() {
  const [ms, setMs] = useState(0);
  const [running, setRunning] = useState(false);
  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setMs((m) => m + 100), 100);
    return () => clearInterval(id);
  }, [running]);
  return (
    <div>
      <p>{Math.floor(ms / 1000)}.{Math.floor((ms % 1000) / 100)} s</p>
      <button onClick={() => setRunning(!running)}>{running ? "Stop" : "Start"}</button>
      <button onClick={() => { setMs(0); setRunning(false); }}>Reset</button>
    </div>
  );
}
//// 12_tictactoe
const LINES = [[0,1,2],[3,4,5],[6,7,8],[0,3,6],[1,4,7],[2,5,8],[0,4,8],[2,4,6]];
const winner = (b) => {
  for (const [x, y, z] of LINES) if (b[x] && b[x] === b[y] && b[y] === b[z]) return b[x];
  return "";
};

function App() {
  const [board, setBoard] = useState(Array(9).fill(""));
  const [turn, setTurn] = useState("X");
  const w = winner(board);
  const play = (i) => {
    setBoard(board.map((c, j) => (j === i ? turn : c)));
    setTurn(turn === "X" ? "O" : "X");
  };
  return (
    <div>
      <p>{w ? "Winner: " + w : board.includes("") ? "Turn: " + turn : "Draw"}</p>
      {[0, 1, 2].map((r) => (
        <p key={r}>{[0, 1, 2].map((c) => board[r * 3 + c] || ".").join("|")}</p>
      ))}
      {board.map((c, i) => (
        <button key={i} onClick={() => play(i)} disabled={c !== "" || w !== ""}>cell {i + 1}</button>
      ))}
      <button onClick={() => { setBoard(Array(9).fill("")); setTurn("X"); }}>New game</button>
    </div>
  );
}
