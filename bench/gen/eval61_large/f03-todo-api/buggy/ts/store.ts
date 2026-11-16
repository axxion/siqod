export interface Todo {
  id: number;
  title: string;
  done: boolean;
}

export class Store {
  items: Todo[] = [];
  next = 1;

  add(title: string): Todo {
    const todo: Todo = { id: this.items.length + 1, title, done: false };
    this.items.push(todo);
    this.next++;
    return todo;
  }

  find(id: number): Todo | null {
    for (const t of this.items) {
      if (t.id === id) return t;
    }
    return null;
  }

  update(id: number, title: string | null, done: boolean | null): Todo {
    const t = this.find(id) as Todo;
    if (title !== null) t.title = title;
    if (done !== null) t.done = done;
    return t;
  }

  remove(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }

  list(done: boolean | null): Todo[] {
    if (done === null) return [...this.items];
    return this.items.filter((t) => t.done === done);
  }
}
