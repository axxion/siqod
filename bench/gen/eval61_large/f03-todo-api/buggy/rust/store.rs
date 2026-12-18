#[derive(Clone)]
pub struct Todo {
    pub id: u64,
    pub title: String,
    pub done: bool,
}

pub struct Store {
    items: Vec<Todo>,
    next: u64,
}

impl Store {
    pub fn new() -> Store {
        Store { items: Vec::new(), next: 1 }
    }

    pub fn add(&mut self, title: String) -> Todo {
        let todo = Todo { id: self.items.len() as u64 + 1, title, done: false };
        self.items.push(todo.clone());
        self.next += 1;
        todo
    }

    pub fn find(&self, id: u64) -> Option<&Todo> {
        self.items.iter().find(|t| t.id == id)
    }

    pub fn update(&mut self, id: u64, title: Option<String>, done: Option<bool>) -> Option<Todo> {
        let t = self.items.iter_mut().find(|t| t.id == id)?;
        if let Some(title) = title {
            t.title = title;
        }
        if let Some(done) = done {
            t.done = done;
        }
        Some(t.clone())
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|t| t.id != id);
    }

    pub fn list(&self, done: Option<bool>) -> Vec<Todo> {
        match done {
            None => self.items.clone(),
            Some(d) => self.items.iter().filter(|t| t.done == d).cloned().collect(),
        }
    }
}
