use std::cmp::Reverse;

use crate::{Status, Task, View};

impl<'a> View<'a> {
    pub fn search(self, text: &str) -> Vec<&'a Task> {
        let text = text.to_lowercase();
        let words: Vec<_> = text.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<_> = self
            .tasks()
            .filter(|task| has_all(&self.searchable_text(task), &words))
            .collect();
        found.sort_by_cached_key(|task| {
            let title = task.title.as_str().to_lowercase();
            let is_open = task.status == Status::Open;
            let is_in_title = has_all(&title, &words);
            (Reverse(is_open), Reverse(is_in_title), title, task.id)
        });
        found
    }

    fn searchable_text(self, task: &Task) -> String {
        let notes = [&task.notes.current]
            .into_iter()
            .chain(&task.notes.others)
            .map(|version| version.text.as_str());
        let steps = task.checklist.iter().map(|item| item.text.as_str());
        let labels = self
            .project(task.project)
            .into_iter()
            .flat_map(|project| &project.board.labels)
            .filter(|(id, _)| task.labels.contains(id))
            .map(|(_, name)| name.as_str());
        let parts: Vec<_> = [task.title.as_str()]
            .into_iter()
            .chain(notes)
            .chain(steps)
            .chain(labels)
            .collect();
        parts.join("\n").to_lowercase()
    }
}

fn has_all(text: &str, words: &[&str]) -> bool {
    words.iter().all(|word| text.contains(word))
}
