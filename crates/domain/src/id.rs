use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

macro_rules! ids {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl From<Uuid> for $name {
            fn from(id: Uuid) -> Self {
                Self(id)
            }
        }

        impl $name {
            pub fn as_uuid(self) -> Uuid {
                self.0
            }
        }
    )+};
}

ids!(
    ActionId,
    CalendarId,
    ChecklistItemId,
    ColumnId,
    DeviceId,
    LabelId,
    ProjectId,
    SeriesId,
    TaskId,
    UserId
);
