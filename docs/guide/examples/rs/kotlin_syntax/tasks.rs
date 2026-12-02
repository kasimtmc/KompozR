use kompoz::prelude::*;

// A data class: a struct with Clone and PartialEq (equals, copy); a default: a constructor of your own.
#[derive(Clone, PartialEq, Debug)]
pub struct Task {
    pub title: String,
    pub done: bool,
}

impl Task {
    pub fn new(title: &str) -> Task {
        Task { title: title.to_string(), done: false }
    }
}

// A sealed interface of objects and data classes: an enum.
#[derive(Clone, PartialEq, Debug)]
pub enum Filter {
    All,
    Pending,
    Search(String),
}

// An extension function: a trait of yours, implemented for the type.
pub trait Visible {
    fn visible(&self, filter: &Filter) -> Vec<Task>;
}

impl Visible for [Task] {
    fn visible(&self, filter: &Filter) -> Vec<Task> {
        match filter {
            Filter::All => self.to_vec(),
            Filter::Pending => self.iter().filter(|t| !t.done).cloned().collect(),
            Filter::Search(text) => {
                self.iter().filter(|t| t.title.to_lowercase().contains(&text.to_lowercase())).cloned().collect()
            }
        }
    }
}

#[kompozable]
pub fn TaskList(tasks: Vec<Task>, filter: Filter) {
    let shown = tasks.visible(&filter);
    Column(
        content = || {
            Text(format!("{} of {}", shown.len(), tasks.len()));
            for task in &shown {
                Text(if task.done { format!("✓ {}", task.title) } else { task.title.clone() });
            }
        },
    );
}
