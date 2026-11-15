//! Attach Task To This Event and Attach a Task To This Log: a scheduled task that runs a
//! program when the event (or any event of the log) is logged on this computer.

use crate::dialogs::TaskForm;
use crate::platform::tasks::{self, EventTrigger};
use crate::rt;
use crate::table::Base;
use crate::window::Main;
use std::rc::Rc;

impl Main {
    /// Attach Task To This Event: for the selected event's log, source and ID.
    pub async fn attach_task_to_event(self: Rc<Self>) {
        let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) else { return };
        let trigger = EventTrigger { log: e.channel.to_string(), source: Some(e.provider.to_string()), event_id: Some(e.event_id as u32) };
        self.attach_task(trigger).await;
    }

    /// Attach a Task To This Log: for every event of the open log.
    pub async fn attach_task_to_log(self: Rc<Self>) {
        let Some(Base::Channel(log)) = self.current().map(|c| c.base) else { return };
        self.attach_task(EventTrigger { log, source: None, event_id: None }).await;
    }

    async fn attach_task(&self, trigger: EventTrigger) {
        if self.dialogs.is_open() {
            return;
        }
        // Tasks are created with this computer's Task Scheduler, for this computer's logs.
        if self.session().computer.is_some() {
            self.dialogs.message(tr!("task.title"), tr!("task.error.remote")).await;
            return;
        }
        let mut form = TaskForm { name: trigger.default_name(), ..Default::default() };
        let mut error: Option<String> = None;
        loop {
            let Some(f) = self.dialogs.attach_task(self.hwnd, &trigger, &form, error.as_deref()).await else { return };
            form = f;
            let (name, description, t, action) = (form.name.clone(), form.description.clone(), trigger.clone(), form.action.clone());
            match rt::background(move || tasks::create(&name, &description, &t, &action)).await {
                Ok(()) => {
                    self.set_status(&tr!("status.task.created", name = form.name, folder = tasks::FOLDER.trim_start_matches('\\')));
                    return;
                }
                Err(e) => error = Some(tr!("task.error", error = e)),
            }
        }
    }
}
