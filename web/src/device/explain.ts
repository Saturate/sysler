import type { RefusedChange } from './device'

export function explain(why: RefusedChange['why']): string {
  switch (why) {
    case 'not_found':
      return 'it is no longer there, or you can no longer see it'
    case 'not_allowed':
      return 'you may not change this project'
    case 'last_owner':
      return 'a project needs at least one owner'
    case 'repeat_needs_due_date':
      return 'a repeating task needs a due date'
    case 'reminder_needs_due_date':
      return 'a reminder needs a due date'
    case 'task_is_done':
      return 'the task is already done'
    case 'task_in_trash':
      return 'the task is in the trash'
    case 'outside_calendar':
      return 'the date is too far away'
    case 'nothing_to_undo':
      return 'there is nothing left to undo'
    case 'changed_since':
      return 'somebody changed it in the meantime'
    case 'unknown_person':
      return 'that person has never signed in'
    case 'not_a_member':
      return 'that person is not in the project'
    case 'id_taken':
    case 'action_id_reused':
    case 'invalid_request':
      return 'the server did not understand it'
  }
}
