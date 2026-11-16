package main

type Todo struct {
	ID    int    `json:"id"`
	Title string `json:"title"`
	Done  bool   `json:"done"`
}

type Store struct {
	items []*Todo
	next  int
}

func newStore() *Store {
	return &Store{next: 1}
}

func (s *Store) add(title string) *Todo {
	todo := &Todo{ID: len(s.items) + 1, Title: title}
	s.items = append(s.items, todo)
	s.next++
	return todo
}

func (s *Store) find(id int) *Todo {
	for _, t := range s.items {
		if t.ID == id {
			return t
		}
	}
	return nil
}

func (s *Store) update(id int, title *string, done *bool) *Todo {
	t := s.find(id)
	if title != nil {
		t.Title = *title
	}
	if done != nil {
		t.Done = *done
	}
	return t
}

func (s *Store) remove(id int) {
	var kept []*Todo
	for _, t := range s.items {
		if t.ID != id {
			kept = append(kept, t)
		}
	}
	s.items = kept
}

func (s *Store) list(done *bool) []*Todo {
	out := []*Todo{}
	for _, t := range s.items {
		if done == nil || t.Done == *done {
			out = append(out, t)
		}
	}
	return out
}
