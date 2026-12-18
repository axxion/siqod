class Store:
    def __init__(self):
        self.items = []
        self.next = 1

    def add(self, title):
        todo = {"id": len(self.items) + 1, "title": title, "done": False}
        self.items.append(todo)
        self.next += 1
        return todo

    def find(self, id):
        for t in self.items:
            if t["id"] == id:
                return t
        return None

    def update(self, id, title, done):
        t = self.find(id)
        if title is not None:
            t["title"] = title
        if done is not None:
            t["done"] = done
        return t

    def remove(self, id):
        self.items = [t for t in self.items if t["id"] != id]

    def list(self, done):
        if done is None:
            return list(self.items)
        return [t for t in self.items if t["done"] == done]
