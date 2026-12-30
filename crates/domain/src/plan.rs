use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::{
    Action, ActionId, AppliesTo, Change, ChecklistChange, ChecklistItem, ChecklistItemId,
    ChecklistMove, Column, ColumnId, Conflict, Due, Edit, Field, LabelId, Notes, Outcome,
    Placement, Project, ProjectChange, ProjectChangeKind, ProjectId, Refusal, Repeat, RepeatRule,
    Role, SeriesId, State, Status, Submission, Swap, Task, TaskChangeKind, TaskEdit, Title, Turns,
    UserId,
};

impl State {
    pub(crate) fn plan(&self, submission: &Submission) -> Result<Outcome, Refusal> {
        match &submission.action {
            Action::CreateProject { project, name } => {
                if self.projects.contains_key(project) {
                    return Err(Refusal::IdTaken);
                }
                let created = Project::new(*project, name.clone(), submission.actor);
                Ok(project_changed(
                    *project,
                    ProjectChangeKind::Created(Box::new(created)),
                ))
            }
            Action::RenameProject { project, name } => {
                let current = &self.existing_project(*project)?.name;
                if *current == name.to {
                    return Ok(Outcome::default());
                }
                let swap = Swap {
                    from: current.clone(),
                    to: name.to.clone(),
                };
                Ok(project_changed(*project, ProjectChangeKind::Name(swap))
                    .overwriting(Field::ProjectName, *current != name.seen))
            }
            Action::ArchiveProject { project, archived } => {
                let from = self.existing_project(*project)?.archived;
                if from == *archived {
                    return Ok(Outcome::default());
                }
                let swap = Swap {
                    from,
                    to: *archived,
                };
                Ok(project_changed(*project, ProjectChangeKind::Archived(swap)))
            }
            Action::SetMember {
                project,
                user,
                role,
            } => set_member(self.existing_project(*project)?, *user, Some(*role)),
            Action::RemoveMember { project, user } => {
                set_member(self.existing_project(*project)?, *user, None)
            }
            Action::AddColumn {
                project,
                column,
                name,
                rank,
            } => {
                let project = self.existing_project(*project)?;
                if project.board.columns.contains_key(column) {
                    return Err(Refusal::IdTaken);
                }
                let added = Column {
                    name: name.clone(),
                    rank: rank.clone(),
                };
                Ok(column_changed(project, *column, None, Some(added)))
            }
            Action::RenameColumn {
                project,
                column,
                name,
            } => {
                let project = self.existing_project(*project)?;
                let current = column_of(project, *column)?;
                let renamed = Column {
                    name: name.to.clone(),
                    ..current.clone()
                };
                let overwrites = current.name != name.seen && current.name != name.to;
                Ok(
                    column_changed(project, *column, Some(current), Some(renamed))
                        .overwriting(Field::ColumnName, overwrites),
                )
            }
            Action::MoveColumn {
                project,
                column,
                rank,
            } => {
                let project = self.existing_project(*project)?;
                let current = column_of(project, *column)?;
                let moved = Column {
                    rank: rank.to.clone(),
                    ..current.clone()
                };
                let overwrites = current.rank != rank.seen && current.rank != rank.to;
                Ok(column_changed(project, *column, Some(current), Some(moved))
                    .overwriting(Field::ColumnOrder, overwrites))
            }
            Action::RemoveColumn { project, column } => {
                let project = self.existing_project(*project)?;
                let current = column_of(project, *column)?;
                let mut outcome = column_changed(project, *column, Some(current), None);
                if project.board.is_done_column(Some(*column)) {
                    outcome
                        .changes
                        .extend(done_column_changed(project, None).changes);
                }
                Ok(outcome)
            }
            Action::SetDoneColumn { project, column } => {
                let project = self.existing_project(*project)?;
                if let Some(column) = column.to {
                    column_of(project, column)?;
                }
                let current = project.board.done_column;
                let overwrites = current != column.seen && current != column.to;
                Ok(done_column_changed(project, column.to)
                    .overwriting(Field::DoneColumn, overwrites))
            }
            Action::SetUnassignedReminders { project, remind } => {
                let from = self.existing_project(*project)?.reminders.when_unassigned;
                Ok(setting_changed(
                    *project,
                    from,
                    remind,
                    Field::UnassignedReminders,
                    ProjectChangeKind::UnassignedReminders,
                ))
            }
            Action::SetWholeDayReminderTime { project, time } => {
                let from = self
                    .existing_project(*project)?
                    .reminders
                    .whole_day_tasks_at;
                Ok(setting_changed(
                    *project,
                    from,
                    time,
                    Field::WholeDayReminderTime,
                    ProjectChangeKind::WholeDayReminderTime,
                ))
            }
            Action::AddLabel {
                project,
                label,
                name,
            } => {
                let project = self.existing_project(*project)?;
                if project.board.labels.contains_key(label) {
                    return Err(Refusal::IdTaken);
                }
                Ok(label_changed(project, *label, None, Some(name)))
            }
            Action::RenameLabel {
                project,
                label,
                name,
            } => {
                let project = self.existing_project(*project)?;
                let current = label_of(project, *label)?;
                let overwrites = *current != name.seen && *current != name.to;
                Ok(
                    label_changed(project, *label, Some(current), Some(&name.to))
                        .overwriting(Field::LabelName, overwrites),
                )
            }
            Action::RemoveLabel { project, label } => {
                let project = self.existing_project(*project)?;
                let current = label_of(project, *label)?;
                Ok(label_changed(project, *label, Some(current), None))
            }
            Action::CreateTask {
                project,
                task,
                title,
            } => {
                if self.tasks.contains_key(task) {
                    return Err(Refusal::IdTaken);
                }
                let board = &self.existing_project(*project)?.board;
                Ok(Outcome::default().creating(Task {
                    placement: board.first_open_place(),
                    ..Task::new(*task, *project, title.clone(), Notes::blank(submission.id))
                }))
            }
            Action::SetTitle { task, title } => {
                let task = self.active(*task, submission.at)?;
                Ok(edited(
                    task,
                    &task.title,
                    title,
                    Field::Title,
                    TaskEdit::Title,
                ))
            }
            Action::SetDue {
                task,
                due,
                applies_to,
            } => {
                let task = self.active(*task, submission.at)?;
                if task.repeat.is_some() && due.to.is_none() {
                    return Err(Refusal::RepeatNeedsDueDate);
                }
                let outcome = edited(task, &task.due, due, Field::Due, TaskEdit::Due);
                Ok(match applies_to {
                    AppliesTo::ThisOccurrence => outcome,
                    AppliesTo::WholeSeries => move_series(outcome, task, due.to.as_ref()),
                })
            }
            Action::SetRepeat { task, repeat } => {
                set_repeat(self.active(*task, submission.at)?, repeat, submission.id)
            }
            Action::SetTurns { task, turns } => {
                let task = self.active(*task, submission.at)?;
                set_turns(task, self.existing_project(task.project)?, turns)
            }
            Action::SetPriority { task, priority } => {
                let task = self.active(*task, submission.at)?;
                Ok(edited(
                    task,
                    &task.priority,
                    priority,
                    Field::Priority,
                    TaskEdit::Priority,
                ))
            }
            Action::SetReminder { task, reminder } => {
                let task = self.active(*task, submission.at)?;
                if reminder.to.is_some() && task.due.is_none() {
                    return Err(Refusal::ReminderNeedsDueDate);
                }
                let outcome = edited(
                    task,
                    &task.reminder,
                    reminder,
                    Field::Reminder,
                    TaskEdit::Reminder,
                );
                let set_by = Swap {
                    from: task.reminder_set_by,
                    to: reminder.to.map(|_| submission.actor),
                };
                if outcome.changes.is_empty() || set_by.from == set_by.to {
                    return Ok(outcome);
                }
                Ok(outcome.editing(task, TaskEdit::ReminderSetBy(set_by)))
            }
            Action::CompleteTask { task, completed_at } => {
                let completed_at = (*completed_at).min(submission.at);
                self.complete(
                    self.active(*task, submission.at)?,
                    completed_at,
                    submission.actor,
                )
            }
            Action::ReopenTask { task } => {
                let task = self.active(*task, submission.at)?;
                Ok(match task.status {
                    Status::Open => Outcome::default(),
                    Status::Done { .. } => {
                        let board = &self.existing_project(task.project)?.board;
                        let outcome = if board.is_done_column(task.placement.column) {
                            placed(task, board.first_open_place())
                        } else {
                            Outcome::default()
                        };
                        reopened(outcome, task)
                    }
                })
            }
            Action::AddChecklistItem { task, item, text } => {
                let task = self.active(*task, submission.at)?;
                if task.checklist.iter().any(|existing| existing.id == *item) {
                    return Err(Refusal::IdTaken);
                }
                let added = ChecklistItem {
                    id: *item,
                    text: text.clone(),
                    done: false,
                };
                Ok(checklist_changed(
                    task,
                    *item,
                    task.checklist.len(),
                    None,
                    Some(added),
                ))
            }
            Action::RenameChecklistItem { task, item, text } => {
                let task = self.active(*task, submission.at)?;
                let (position, current) = checklist_item(task, *item)?;
                let renamed = ChecklistItem {
                    text: text.to.clone(),
                    ..current.clone()
                };
                let overwrites = current.text != text.seen && current.text != text.to;
                Ok(
                    checklist_changed(task, *item, position, Some(current), Some(renamed))
                        .overwriting(Field::ChecklistItem, overwrites),
                )
            }
            Action::SetChecklistItemDone { task, item, done } => {
                let task = self.active(*task, submission.at)?;
                let (position, current) = checklist_item(task, *item)?;
                let ticked = ChecklistItem {
                    done: *done,
                    ..current.clone()
                };
                Ok(checklist_changed(
                    task,
                    *item,
                    position,
                    Some(current),
                    Some(ticked),
                ))
            }
            Action::MoveChecklistItem { task, item, after } => {
                let task = self.active(*task, submission.at)?;
                let (from, _) = checklist_item(task, *item)?;
                let to = match after {
                    None => 0,
                    Some(after) => match checklist_item(task, *after)?.0 {
                        neighbour if neighbour < from => neighbour + 1,
                        neighbour => neighbour,
                    },
                };
                if from == to {
                    return Ok(Outcome::default());
                }
                let moved = ChecklistMove {
                    item: *item,
                    position: Swap { from, to },
                };
                Ok(Outcome::changed(task, TaskEdit::ChecklistOrder(moved)))
            }
            Action::RemoveChecklistItem { task, item } => {
                let task = self.active(*task, submission.at)?;
                let (position, current) = checklist_item(task, *item)?;
                Ok(checklist_changed(
                    task,
                    *item,
                    position,
                    Some(current),
                    None,
                ))
            }
            Action::EditNotes {
                task,
                based_on,
                text,
            } => {
                let task = self.active(*task, submission.at)?;
                let edited = task.notes.edited(submission.id, *based_on, text);
                let kept_both = edited.others.len() > task.notes.others.len();
                Ok(notes_changed(task, edited, kept_both))
            }
            Action::ResolveNotes {
                task,
                resolves,
                text,
            } => {
                let task = self.active(*task, submission.at)?;
                let resolved = task.notes.resolved(submission.id, resolves, text);
                let kept_both = !resolved.current.is_from(submission.id);
                Ok(notes_changed(task, resolved, kept_both))
            }
            Action::MoveTask { task, project } => {
                let task = self.active(*task, submission.at)?;
                let moved = edited(
                    task,
                    &task.project,
                    project,
                    Field::Project,
                    TaskEdit::Project,
                );
                if task.project == project.to {
                    return Ok(moved);
                }
                Ok(leaving_behind_what_does_not_fit(
                    moved,
                    task,
                    self.existing_project(project.to)?,
                ))
            }
            Action::MoveCard {
                task,
                placement,
                moved_at,
            } => {
                let task = self.active(*task, submission.at)?;
                let project = self.existing_project(task.project)?;
                if let Some(column) = placement.to.column {
                    column_of(project, column)?;
                }
                let moved = edited(
                    task,
                    &task.placement,
                    placement,
                    Field::Placement,
                    TaskEdit::Placement,
                );
                let was_in_done = project.board.is_done_column(task.placement.column);
                let is_in_done = project.board.is_done_column(placement.to.column);
                match task.status {
                    Status::Open if is_in_done => {
                        let moved_at = (*moved_at).min(submission.at);
                        self.finish(moved, task, moved_at, submission.actor)
                    }
                    Status::Done { .. } if was_in_done && !is_in_done => Ok(reopened(moved, task)),
                    _ => Ok(moved),
                }
            }
            Action::SetLabel { task, label, on } => {
                let task = self.active(*task, submission.at)?;
                if *on {
                    label_of(self.existing_project(task.project)?, *label)?;
                }
                let from = task.labels.contains(label);
                Ok(switched(task, from, *on, |on| TaskEdit::Label {
                    label: *label,
                    on,
                }))
            }
            Action::SetAssignee {
                task,
                user,
                assigned,
            } => {
                let task = self.active(*task, submission.at)?;
                if *assigned && self.role_in(task.project, *user).is_none() {
                    return Err(Refusal::NotAMember);
                }
                let from = task.assignees.contains(user);
                Ok(switched(task, from, *assigned, |assigned| {
                    TaskEdit::Assignee {
                        user: *user,
                        assigned,
                    }
                }))
            }
            Action::DeleteTask { task } => {
                let task = self.existing(*task, submission.at)?;
                Ok(match task.trashed_at {
                    Some(_) => Outcome::default(),
                    None => trashed_changed(task, Some(submission.at)),
                })
            }
            Action::RestoreTask { task } => {
                let task = self.existing(*task, submission.at)?;
                Ok(match task.trashed_at {
                    Some(_) => trashed_changed(task, None),
                    None => Outcome::default(),
                })
            }
            Action::Undo { action } => self.undo(*action, submission),
        }
    }

    fn complete(&self, task: &Task, at: Timestamp, by: UserId) -> Result<Outcome, Refusal> {
        if task.status != Status::Open {
            return Ok(Outcome::default());
        }
        let board = &self.existing_project(task.project)?.board;
        let outcome = match board.done_column {
            Some(column) if task.placement.column != Some(column) => placed(
                task,
                Placement {
                    column: Some(column),
                    ..Placement::default()
                },
            ),
            _ => Outcome::default(),
        };
        self.finish(outcome, task, at, by)
    }

    fn finish(
        &self,
        outcome: Outcome,
        task: &Task,
        at: Timestamp,
        by: UserId,
    ) -> Result<Outcome, Refusal> {
        let done = TaskEdit::Status(Swap {
            from: Status::Open,
            to: Status::Done { at, by },
        });
        let outcome = outcome.editing(task, done);
        let (Some(repeat), Some(due)) = (&task.repeat, &task.due) else {
            return Ok(outcome);
        };
        let upcoming = repeat.after(due, at)?;
        let project = self.existing_project(task.project)?;
        let next = Task {
            placement: project.board.first_open_place(),
            ..task.following(upcoming.task_id_following(task.id), upcoming)
        }
        .with_the_next_turn(project);
        if self.tasks.contains_key(&next.id) {
            return Err(Refusal::IdTaken);
        }
        let handed_over = TaskEdit::Repeat(Swap {
            from: Some(repeat.clone()),
            to: None,
        });
        Ok(outcome.editing(task, handed_over).creating(next))
    }

    fn undo(&self, action: ActionId, submission: &Submission) -> Result<Outcome, Refusal> {
        let changes = self
            .undoable(action, submission.actor)?
            .task_changes()
            .rev()
            .map(|change| {
                let current = self.existing(change.task, submission.at)?;
                let inverse = change.inverse(current.project);
                if !inverse.starts_from(current) {
                    return Err(Refusal::ChangedSince);
                }
                if current.trashed_at.is_some() && !inverse.is_about_trash() {
                    return Err(Refusal::TaskInTrash);
                }
                Ok(inverse)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut touched = BTreeMap::new();
        for change in &changes {
            if let TaskChangeKind::Edited(edit) = &change.kind {
                let current = self.existing(change.task, submission.at)?;
                edit.apply_to(
                    touched
                        .entry(change.task)
                        .or_insert_with(|| current.clone()),
                );
            }
        }
        if !touched.values().all(Task::has_what_its_repeat_needs) {
            return Err(Refusal::ChangedSince);
        }
        Ok(Outcome {
            changes: changes.into_iter().map(Change::Task).collect(),
            conflicts: Vec::new(),
        })
    }
}

fn project_changed(project: ProjectId, kind: ProjectChangeKind) -> Outcome {
    Outcome {
        changes: vec![Change::Project(ProjectChange { project, kind })],
        conflicts: Vec::new(),
    }
}

fn setting_changed<T: Copy + PartialEq>(
    project: ProjectId,
    from: T,
    edit: &Edit<T>,
    field: Field,
    kind: fn(Swap<T>) -> ProjectChangeKind,
) -> Outcome {
    if from == edit.to {
        return Outcome::default();
    }
    let swap = Swap { from, to: edit.to };
    project_changed(project, kind(swap)).overwriting(field, from != edit.seen)
}

fn column_of(project: &Project, column: ColumnId) -> Result<&Column, Refusal> {
    project.board.columns.get(&column).ok_or(Refusal::NotFound)
}

fn label_of(project: &Project, label: LabelId) -> Result<&Title, Refusal> {
    project.board.labels.get(&label).ok_or(Refusal::NotFound)
}

fn column_changed(
    project: &Project,
    column: ColumnId,
    from: Option<&Column>,
    to: Option<Column>,
) -> Outcome {
    if from == to.as_ref() {
        return Outcome::default();
    }
    let swap = Swap {
        from: from.cloned(),
        to,
    };
    project_changed(project.id, ProjectChangeKind::Column { column, swap })
}

fn done_column_changed(project: &Project, to: Option<ColumnId>) -> Outcome {
    let from = project.board.done_column;
    if from == to {
        return Outcome::default();
    }
    project_changed(project.id, ProjectChangeKind::DoneColumn(Swap { from, to }))
}

fn placed(task: &Task, to: Placement) -> Outcome {
    if task.placement == to {
        return Outcome::default();
    }
    let swap = Swap {
        from: task.placement.clone(),
        to,
    };
    Outcome::changed(task, TaskEdit::Placement(swap))
}

fn reopened(outcome: Outcome, task: &Task) -> Outcome {
    let swap = Swap {
        from: task.status,
        to: Status::Open,
    };
    outcome.editing(task, TaskEdit::Status(swap))
}

fn label_changed(
    project: &Project,
    label: LabelId,
    from: Option<&Title>,
    to: Option<&Title>,
) -> Outcome {
    if from == to {
        return Outcome::default();
    }
    let name = Swap {
        from: from.cloned(),
        to: to.cloned(),
    };
    project_changed(project.id, ProjectChangeKind::Label { label, name })
}

fn switched(
    task: &Task,
    from: bool,
    to: bool,
    edit: impl FnOnce(Swap<bool>) -> TaskEdit,
) -> Outcome {
    if from == to {
        return Outcome::default();
    }
    Outcome::changed(task, edit(Swap { from, to }))
}

fn leaving_behind_what_does_not_fit(
    mut outcome: Outcome,
    task: &Task,
    target: &Project,
) -> Outcome {
    let removed = || Swap {
        from: true,
        to: false,
    };
    if task.placement != Placement::default() {
        let swap = Swap {
            from: task.placement.clone(),
            to: Placement::default(),
        };
        outcome = outcome.editing(task, TaskEdit::Placement(swap));
    }
    for label in &task.labels {
        let edit = TaskEdit::Label {
            label: *label,
            on: removed(),
        };
        outcome = outcome.editing(task, edit);
    }
    for user in &task.assignees {
        if target.role_of(*user).is_none() {
            let edit = TaskEdit::Assignee {
                user: *user,
                assigned: removed(),
            };
            outcome = outcome.editing(task, edit);
        }
    }
    let Some(repeat) = &task.repeat else {
        return outcome;
    };
    let Some(turns) = &repeat.turns else {
        return outcome;
    };
    let still = turns.within(target);
    let now = still.as_ref().map(Turns::now);
    if still.as_ref() != Some(turns) {
        outcome = turns_changed(outcome, task, repeat, still);
    }
    if let Some(now) = now.filter(|now| *now != turns.now()) {
        let before = Some(turns.now()).filter(|user| target.role_of(*user).is_some());
        outcome = handed_to(outcome, task, before, now);
    }
    outcome
}

fn set_member(project: &Project, user: UserId, to: Option<Role>) -> Result<Outcome, Refusal> {
    let from = project.role_of(user);
    if from == to {
        return Ok(Outcome::default());
    }
    if project.is_only_owner(user) {
        return Err(Refusal::LastOwner);
    }
    let role = Swap { from, to };
    Ok(project_changed(
        project.id,
        ProjectChangeKind::Member { user, role },
    ))
}

fn move_series(outcome: Outcome, task: &Task, to: Option<&Due>) -> Outcome {
    let (Some(repeat), Some(from), Some(to)) = (&task.repeat, &task.due, to) else {
        return outcome;
    };
    let moved = repeat.moved(from, to);
    if moved == *repeat {
        return outcome;
    }
    let swap = Swap {
        from: Some(repeat.clone()),
        to: Some(moved),
    };
    outcome.editing(task, TaskEdit::Repeat(swap))
}

fn set_repeat(
    task: &Task,
    edit: &Edit<Option<RepeatRule>>,
    action: ActionId,
) -> Result<Outcome, Refusal> {
    let current = task.repeat.as_ref().map(|repeat| repeat.rule);
    let overwrites = current != edit.seen && current != edit.to;
    let mut outcome = Outcome::default();
    let repeat = match edit.to {
        None => None,
        Some(_) if task.status != Status::Open => return Err(Refusal::TaskIsDone),
        Some(rule) => {
            let due = task.due.as_ref().ok_or(Refusal::RepeatNeedsDueDate)?;
            let scheduled = rule.first_due(due)?;
            if scheduled != *due {
                outcome = Outcome::changed(
                    task,
                    TaskEdit::Due(Swap {
                        from: Some(due.clone()),
                        to: Some(scheduled.clone()),
                    }),
                );
            }
            Some(Repeat {
                series: task
                    .repeat
                    .as_ref()
                    .map_or_else(|| SeriesId::from(action.as_uuid()), |repeat| repeat.series),
                rule,
                scheduled,
                turns: task.repeat.as_ref().and_then(|repeat| repeat.turns.clone()),
            })
        }
    };
    if repeat != task.repeat {
        let swap = Swap {
            from: task.repeat.clone(),
            to: repeat,
        };
        outcome = outcome.editing(task, TaskEdit::Repeat(swap));
    }
    Ok(outcome.overwriting(Field::Repeat, overwrites))
}

fn set_turns(
    task: &Task,
    project: &Project,
    edit: &Edit<Option<Turns>>,
) -> Result<Outcome, Refusal> {
    let current = task
        .repeat
        .as_ref()
        .and_then(|repeat| repeat.turns.as_ref());
    if current == edit.to.as_ref() {
        return Ok(Outcome::default());
    }
    if task.status != Status::Open {
        return Err(Refusal::TaskIsDone);
    }
    let repeat = task.repeat.as_ref().ok_or(Refusal::TurnsNeedRepeat)?;
    let mut outcome = turns_changed(Outcome::default(), task, repeat, edit.to.clone());
    if let Some(turns) = &edit.to {
        let is_new = |user: &UserId| !current.is_some_and(|turns| turns.order().contains(user));
        let mut joining = turns.order().iter().filter(|user| is_new(user));
        let is_handed_over = current.map(Turns::now) != Some(turns.now());
        if !joining.all(|user| project.lets_change_tasks(*user))
            || (is_handed_over && !project.lets_change_tasks(turns.now()))
        {
            return Err(Refusal::CannotTakeTurns);
        }
        if is_handed_over {
            outcome = handed_to(outcome, task, task.assignees.iter().copied(), turns.now());
        }
    }
    Ok(outcome.overwriting(Field::Turns, current != edit.seen.as_ref()))
}

fn turns_changed(outcome: Outcome, task: &Task, repeat: &Repeat, turns: Option<Turns>) -> Outcome {
    let swap = Swap {
        from: Some(repeat.clone()),
        to: Some(Repeat {
            turns,
            ..repeat.clone()
        }),
    };
    outcome.editing(task, TaskEdit::Repeat(swap))
}

fn handed_to(
    mut outcome: Outcome,
    task: &Task,
    before: impl IntoIterator<Item = UserId>,
    now: UserId,
) -> Outcome {
    let before = before.into_iter().filter(|user| *user != now);
    let changes = before.map(|user| (user, false)).chain([(now, true)]);
    for (user, to) in changes {
        let from = task.assignees.contains(&user);
        if from != to {
            let assigned = Swap { from, to };
            outcome = outcome.editing(task, TaskEdit::Assignee { user, assigned });
        }
    }
    outcome
}

fn notes_changed(task: &Task, to: Notes, kept_both: bool) -> Outcome {
    let swap = Swap {
        from: task.notes.clone(),
        to,
    };
    let mut outcome = Outcome::changed(task, TaskEdit::Notes(swap));
    if kept_both {
        outcome.conflicts.push(Conflict::KeptBothNotes);
    }
    outcome
}

fn trashed_changed(task: &Task, to: Option<Timestamp>) -> Outcome {
    let swap = Swap {
        from: task.trashed_at,
        to,
    };
    Outcome::changed(task, TaskEdit::Trashed(swap))
}

fn checklist_item(task: &Task, id: ChecklistItemId) -> Result<(usize, &ChecklistItem), Refusal> {
    task.checklist
        .iter()
        .enumerate()
        .find(|(_, item)| item.id == id)
        .ok_or(Refusal::NotFound)
}

fn checklist_changed(
    task: &Task,
    item: ChecklistItemId,
    position: usize,
    from: Option<&ChecklistItem>,
    to: Option<ChecklistItem>,
) -> Outcome {
    if from == to.as_ref() {
        return Outcome::default();
    }
    let swap = Swap {
        from: from.cloned(),
        to,
    };
    let change = ChecklistChange {
        item,
        position,
        swap,
    };
    Outcome::changed(task, TaskEdit::Checklist(change))
}

fn edited<T: Clone + PartialEq>(
    task: &Task,
    current: &T,
    edit: &Edit<T>,
    field: Field,
    kind: fn(Swap<T>) -> TaskEdit,
) -> Outcome {
    if *current == edit.to {
        return Outcome::default();
    }
    let swap = Swap {
        from: current.clone(),
        to: edit.to.clone(),
    };
    Outcome::changed(task, kind(swap)).overwriting(field, *current != edit.seen)
}
