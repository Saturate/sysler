use serde::{Serialize, de::DeserializeOwned};
use wasm_bindgen::prelude::*;

use crate::{Planner, rank_between};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = JSON)]
    fn parse(text: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = JSON)]
    fn stringify(value: &JsValue) -> Result<String, JsValue>;
}

fn read<T: DeserializeOwned>(value: &JsValue) -> Result<T, JsValue> {
    serde_json::from_str(&stringify(value)?).map_err(|error| JsError::from(error).into())
}

fn write(value: &impl Serialize) -> Result<JsValue, JsValue> {
    parse(&serde_json::to_string(value).map_err(JsError::from)?)
}

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
import type { Action, Outcome, Project, QuickAddReply, Refusal, Task } from '../../api/schema'

export interface DeviceCopy {
  readonly me: string
  readonly projects: readonly Project[]
  readonly tasks: readonly Task[]
  readonly recent: readonly Sent[]
}

export interface Queued {
  readonly id: string
  readonly at: string
  readonly action: Action
}

export interface Sent extends Queued {
  readonly outcome: Outcome
}

export type Reply =
  | { readonly result: 'accepted'; readonly outcome: Outcome }
  | { readonly result: 'refused'; readonly why: Refusal }

export interface Visible {
  readonly projects: readonly Project[]
  readonly tasks: readonly Task[]
  readonly trash: readonly Task[]
}

export interface DueNow {
  readonly overdue: readonly Task[]
  readonly due: readonly Task[]
  readonly done: readonly Task[]
}

export interface Day {
  readonly due: readonly Task[]
  readonly done: readonly Task[]
}

export interface Typed {
  readonly text: string
  readonly at: string
  readonly zone: string
  readonly project: string | null
}
"#;

#[wasm_bindgen(js_name = rankBetween)]
pub fn exported_rank_between(
    left: Option<String>,
    right: Option<String>,
) -> Result<Option<String>, JsValue> {
    rank_between(left.as_deref(), right.as_deref()).map_err(|error| JsError::from(error).into())
}

#[wasm_bindgen(js_name = Planner)]
pub struct ExportedPlanner(Planner);

#[wasm_bindgen(js_class = Planner)]
impl ExportedPlanner {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "DeviceCopy")] copy: &JsValue,
    ) -> Result<Self, JsValue> {
        Ok(Self(Planner::new(read(copy)?)))
    }

    #[wasm_bindgen(unchecked_return_type = "Reply")]
    pub fn submit(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Queued")] queued: &JsValue,
    ) -> Result<JsValue, JsValue> {
        write(&self.0.submit(read(queued)?))
    }

    #[wasm_bindgen(unchecked_return_type = "Visible")]
    pub fn visible(&self, now: &str) -> Result<JsValue, JsValue> {
        write(&self.0.visible(now.parse().map_err(JsError::from)?))
    }

    #[wasm_bindgen(js_name = dueOn, unchecked_return_type = "DueNow")]
    pub fn due_on(&self, day: &str, zone: &str) -> Result<JsValue, JsValue> {
        let zone = domain::Zone::named(zone).map_err(JsError::from)?;
        write(&self.0.due_on(day.parse().map_err(JsError::from)?, &zone))
    }

    #[wasm_bindgen(unchecked_return_type = "Readonly<Record<string, Day | undefined>>")]
    pub fn days(&self, from: &str, to: &str, zone: &str) -> Result<JsValue, JsValue> {
        let zone = domain::Zone::named(zone).map_err(JsError::from)?;
        let from = from.parse().map_err(JsError::from)?;
        let to = to.parse().map_err(JsError::from)?;
        write(&self.0.days(from, to, &zone))
    }

    #[wasm_bindgen(unchecked_return_type = "readonly Task[]")]
    pub fn search(&self, text: &str) -> Result<JsValue, JsValue> {
        write(&self.0.search(text))
    }

    #[wasm_bindgen(js_name = quickAdd, unchecked_return_type = "QuickAddReply")]
    pub fn quick_add(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Typed")] typed: &JsValue,
    ) -> Result<JsValue, JsValue> {
        write(&self.0.quick_add(&read(typed)?))
    }
}
