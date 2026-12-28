use domain::{DeviceId, Refusal};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    error::ApiError,
    identity::SignedIn,
    ntfy::Ntfy,
    push::{InvalidDevice, NewDevice, Push},
    store::{NewDeviceResult, Store},
};

#[derive(Clone, Default)]
pub struct Channels {
    pub ntfy: Option<Ntfy>,
    pub push: Option<Push>,
}

#[derive(Clone)]
pub struct ReminderChannels {
    store: Store,
    channels: Channels,
}

#[derive(Serialize, ToSchema)]
pub struct ReminderChannelsView {
    ntfy: Option<NtfyTopic>,
    app: Option<AppDevices>,
}

#[derive(Serialize, ToSchema)]
struct NtfyTopic {
    #[schema(example = "https://ntfy.sh/")]
    server: String,
    topic: String,
    on: bool,
}

#[derive(Serialize, ToSchema)]
struct AppDevices {
    key: String,
    devices: Vec<DeviceId>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReminderChannelsChange {
    pub ntfy: bool,
}

#[derive(Serialize, ToSchema)]
pub struct AddedDevice {
    id: DeviceId,
}

impl ReminderChannels {
    pub fn new(store: Store, channels: Channels) -> Self {
        Self { store, channels }
    }

    pub async fn of(&self, caller: &SignedIn) -> Result<ReminderChannelsView, ApiError> {
        let choice = self.store.reminder_choice(caller.user).await?;
        Ok(ReminderChannelsView {
            ntfy: self.channels.ntfy.as_ref().map(|ntfy| NtfyTopic {
                server: ntfy.server().to_owned(),
                topic: choice.topic,
                on: choice.by_ntfy,
            }),
            app: self.channels.push.as_ref().map(|push| AppDevices {
                key: push.public_key().to_owned(),
                devices: choice.devices,
            }),
        })
    }

    pub async fn change(
        &self,
        caller: &SignedIn,
        change: &ReminderChannelsChange,
    ) -> Result<ReminderChannelsView, ApiError> {
        caller.check_may_write()?;
        self.store.remind_by_ntfy(caller.user, change.ntfy).await?;
        self.of(caller).await
    }

    pub async fn add_device(
        &self,
        caller: &SignedIn,
        device: &NewDevice,
    ) -> Result<AddedDevice, ApiError> {
        caller.check_may_write()?;
        let push = self.channels.push.as_ref();
        let push = push.ok_or_else(|| {
            ApiError::invalid("this server is not set up to send reminders to devices")
        })?;
        let sealed = push.seal(device, caller.user)?;
        match self.store.add_device(caller.user, &sealed).await? {
            NewDeviceResult::Added => Ok(AddedDevice { id: sealed.id }),
            NewDeviceResult::TooMany => Err(ApiError::invalid(
                "you have too many devices with reminders, remove one first",
            )),
        }
    }

    pub async fn remove_device(&self, caller: &SignedIn, device: DeviceId) -> Result<(), ApiError> {
        caller.check_may_write()?;
        if self.store.remove_device(caller.user, device).await? {
            Ok(())
        } else {
            Err(ApiError::Refused(Refusal::NotFound))
        }
    }
}

impl From<InvalidDevice> for ApiError {
    fn from(error: InvalidDevice) -> Self {
        match error {
            InvalidDevice::CannotSeal => {
                tracing::error!(%error, "device error");
                Self::Internal
            }
            InvalidDevice::NotAPushService | InvalidDevice::Key => {
                Self::invalid(&error.to_string())
            }
        }
    }
}
