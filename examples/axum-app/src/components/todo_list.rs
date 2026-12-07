use rust_wire::Component;
use serde::{Deserialize, Serialize};

use super::TodoForm;

#[derive(Default, Serialize, Deserialize)]
struct Todo {
    id: u64,
    title: String,
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Todos", layout = crate::render_layout)]
pub struct TodoList {
    todos: Vec<Todo>,
    next_id: u64,
}

#[rust_wire::actions]
impl TodoList {
    #[on("todo-added")]
    pub fn add(&mut self, title: String) {
        self.next_id += 1;
        self.todos.push(Todo { id: self.next_id, title });
    }

    pub fn remove(&mut self, id: u64) {
        self.todos.retain(|todo| todo.id != id);
    }
}
