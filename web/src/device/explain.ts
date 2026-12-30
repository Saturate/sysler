import { t } from '@lingui/core/macro'
import type { RefusedChange } from './device'

export function explain(why: RefusedChange['why']): string {
  switch (why) {
    case 'not_found':
      return t`it is no longer there, or you can no longer see it`
    case 'not_allowed':
      return t`you may not change this project`
    case 'last_owner':
      return t`a project needs at least one owner`
    case 'repeat_needs_due_date':
      return t`a repeating task needs a due date`
    case 'reminder_needs_due_date':
      return t`a reminder needs a due date`
    case 'turns_need_repeat':
      return t`only a repeating task can have people taking turns`
    case 'cannot_take_turns':
      return t`everybody who takes turns must be able to change the project`
    case 'task_is_done':
      return t`the task is already done`
    case 'task_in_trash':
      return t`the task is in the trash`
    case 'outside_calendar':
      return t`the date is too far away`
    case 'nothing_to_undo':
      return t`there is nothing left to undo`
    case 'changed_since':
      return t`somebody changed it in the meantime`
    case 'unknown_person':
      return t`that person has never signed in`
    case 'not_a_member':
      return t`that person is not in the project`
    case 'id_taken':
    case 'action_id_reused':
    case 'invalid_request':
      return t`the server did not understand it`
  }
}
