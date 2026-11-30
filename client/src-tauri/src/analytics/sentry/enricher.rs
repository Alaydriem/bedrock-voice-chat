use std::sync::Arc;

use common::structs::app::DeviceInfo;
use sentry::protocol::{Context, DeviceContext, Event, Log, LogAttribute, OsContext, Value};

use super::{Scrubbed, Scrubber};
use crate::analytics::{PlatformId, SessionContext};

/// Stamps the platform ID and the device description onto everything sent to Sentry.
///
/// Applied in `before_send` and `before_send_log` rather than on a scope. A Sentry scope is
/// copied into each thread's hub the first time that thread reports, so a scope change made later
/// (a platform ID refreshed from the About pane, on a tokio thread) never reaches threads that
/// had already reported. The send callbacks run for every event and log from every thread.
///
/// The same callbacks add the session context (`session_id`, `player_ref`, `server_ref`,
/// `server_kind`, `ref_key`) and run the scrubber over every string that can carry free text.
pub struct SentryEnricher {
    platform_id: Arc<PlatformId>,
    device: Option<DeviceInfo>,
    session: Arc<SessionContext>,
    scrubber: Arc<Scrubber>,
}

impl SentryEnricher {
    const DEVICE_NAME: &'static str = "device_name";

    pub fn new(
        platform_id: Arc<PlatformId>,
        device: Option<DeviceInfo>,
        session: Arc<SessionContext>,
        scrubber: Arc<Scrubber>,
    ) -> Self {
        Self {
            platform_id,
            device,
            session,
            scrubber,
        }
    }

    pub fn new_shared(
        platform_id: Arc<PlatformId>,
        device: Option<DeviceInfo>,
        session: Arc<SessionContext>,
        scrubber: Arc<Scrubber>,
    ) -> Arc<Self> {
        Arc::new(Self::new(platform_id, device, session, scrubber))
    }

    // The session values every event and log carries, absent ones left out.
    fn session_values(&self) -> Vec<(&'static str, String)> {
        let refs = self.session.refs();
        let mut values = vec![
            ("session_id", refs.session_id),
            ("ref_key", self.session.key_id().to_string()),
        ];
        if let Some(player_ref) = refs.player_ref {
            values.push(("player_ref", player_ref));
        }
        if let Some(server_ref) = refs.server_ref {
            values.push(("server_ref", server_ref));
        }
        if let Some(kind) = refs.server_kind {
            values.push(("server_kind", kind.as_str().to_string()));
        }
        values
    }

    fn scrub_string(&self, text: &mut String, refs: &mut Scrubbed) {
        *text = refs.take(self.scrubber.scrub(text));
    }

    fn scrub_value(&self, value: &mut Value, refs: &mut Scrubbed) {
        match value {
            Value::String(text) => self.scrub_string(text, refs),
            Value::Array(items) => items.iter_mut().for_each(|item| self.scrub_value(item, refs)),
            Value::Object(map) => map.values_mut().for_each(|item| self.scrub_value(item, refs)),
            _ => {}
        }
    }

    fn scrub_event(&self, event: &mut Event<'static>) -> Scrubbed {
        let mut refs = Scrubbed::default();
        if let Some(message) = event.message.as_mut() {
            self.scrub_string(message, &mut refs);
        }
        if let Some(entry) = event.logentry.as_mut() {
            self.scrub_string(&mut entry.message, &mut refs);
            entry.params.iter_mut().for_each(|param| self.scrub_value(param, &mut refs));
        }
        for exception in event.exception.values.iter_mut() {
            if let Some(value) = exception.value.as_mut() {
                self.scrub_string(value, &mut refs);
            }
        }
        for breadcrumb in event.breadcrumbs.values.iter_mut() {
            if let Some(message) = breadcrumb.message.as_mut() {
                self.scrub_string(message, &mut refs);
            }
            breadcrumb.data.values_mut().for_each(|value| self.scrub_value(value, &mut refs));
        }
        if let Some(Context::Other(fields)) = event.contexts.get_mut("fields") {
            fields.values_mut().for_each(|value| self.scrub_value(value, &mut refs));
        }
        refs
    }

    pub fn device(&self) -> Option<DeviceInfo> {
        self.device.clone()
    }

    // Empty until setup has read the stored ID. Reporting no user beats reporting an empty one.
    fn user_id(&self) -> Option<String> {
        let id = self.platform_id.get();
        (!id.is_empty()).then_some(id)
    }

    pub fn enrich_event(&self, mut event: Event<'static>) -> Event<'static> {
        let refs = self.scrub_event(&mut event);
        if !refs.player_refs.is_empty() || !refs.server_refs.is_empty() {
            let mut context = sentry::protocol::Map::new();
            context.insert("player_refs".to_string(), refs.player_refs.into());
            context.insert("server_refs".to_string(), refs.server_refs.into());
            event.contexts.insert("refs".to_string(), Context::Other(context));
        }
        // A reference the event already carries came from its own fields and names the player
        // or server it is about; the session's fills only what is missing.
        for (key, value) in self.session_values() {
            event.tags.entry(key.to_string()).or_insert(value);
        }

        if let Some(id) = self.user_id() {
            let mut user = event.user.take().unwrap_or_default();
            user.id = Some(id);
            event.user = Some(user);
        }

        let Some(device) = self.device.as_ref() else {
            return event;
        };

        // Merged into what the context integration already wrote, so its `arch` and kernel
        // version survive where the probe has nothing better.
        let mut os = match event.contexts.remove("os") {
            Some(Context::Os(os)) => *os,
            _ => OsContext::default(),
        };
        os.name = Some(device.os_name.clone());
        os.version = device.os_version.clone();
        os.build = device.os_build.clone();
        if device.kernel_version.is_some() {
            os.kernel_version = device.kernel_version.clone();
        }
        event.contexts.insert("os".to_string(), os.into());

        let mut hardware = match event.contexts.remove("device") {
            Some(Context::Device(hardware)) => *hardware,
            _ => DeviceContext::default(),
        };
        hardware.model = device.model.clone();
        hardware.model_id = device.model_id.clone();
        hardware.family = device.family.clone();
        if let Some(manufacturer) = device.manufacturer.as_ref() {
            hardware
                .other
                .insert("manufacturer".to_string(), manufacturer.clone().into());
        }
        if let Some(brand) = device.brand.as_ref() {
            hardware
                .other
                .insert("brand".to_string(), brand.clone().into());
        }
        event.contexts.insert("device".to_string(), hardware.into());

        event
    }

    pub fn enrich_log(&self, mut log: Log) -> Log {
        let mut refs = Scrubbed::default();
        log.body = refs.take(self.scrubber.scrub(&log.body));
        for (key, LogAttribute(value)) in log.attributes.iter_mut() {
            match value {
                Value::String(text) if key == Self::DEVICE_NAME => {
                    *text = refs.take(self.scrubber.scrub_device_name(text));
                }
                _ => self.scrub_value(value, &mut refs),
            }
        }
        if !refs.player_refs.is_empty() {
            log.attributes.insert(
                "player_refs".to_string(),
                LogAttribute(refs.player_refs.join(",").into()),
            );
        }
        if !refs.server_refs.is_empty() {
            log.attributes.insert(
                "server_refs".to_string(),
                LogAttribute(refs.server_refs.join(",").into()),
            );
        }
        for (key, value) in self.session_values() {
            log.attributes
                .entry(key.to_string())
                .or_insert_with(|| LogAttribute(value.into()));
        }

        if let Some(id) = self.user_id() {
            log.attributes
                .insert("user.id".to_string(), LogAttribute(id.into()));
        }

        let Some(device) = self.device.as_ref() else {
            return log;
        };

        // Overrides the `os.name` / `os.version` the SDK cached at startup from `uname`, which
        // on a phone reads `Linux` or `Darwin` with a kernel version.
        log.attributes.insert(
            "os.name".to_string(),
            LogAttribute(device.os_name.clone().into()),
        );
        let optional = [
            ("os.version", &device.os_version),
            ("os.build", &device.os_build),
            ("os.kernel_version", &device.kernel_version),
            ("device.manufacturer", &device.manufacturer),
            ("device.brand", &device.brand),
            ("device.model", &device.model),
            ("device.model_id", &device.model_id),
            ("device.family", &device.family),
        ];
        for (key, value) in optional {
            if let Some(value) = value {
                log.attributes
                    .insert(key.to_string(), LogAttribute(value.clone().into()));
            }
        }

        log
    }

    /// The `before_send` / `before_send_log` callbacks for `sentry::ClientOptions`.
    pub fn install(self: &Arc<Self>, options: &mut sentry::ClientOptions) {
        let events = self.clone();
        options.before_send = Some(Arc::new(move |event| Some(events.enrich_event(event))));
        let logs = self.clone();
        options.before_send_log = Some(Arc::new(move |log| Some(logs.enrich_log(log))));
    }
}
