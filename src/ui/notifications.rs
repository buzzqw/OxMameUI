use eframe::egui;
use egui_toast::{Toast, ToastKind, ToastOptions, Toasts};

pub struct NotificationManager {
    toasts: Toasts,
}

impl NotificationManager {
    pub fn new() -> Self {
        let toasts = Toasts::new()
            .anchor(egui::Align2::RIGHT_TOP, (16.0, 16.0))
            .direction(egui::Direction::BottomUp);
        Self { toasts }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.toasts.show(ctx);
    }

    pub fn info(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.emit(ToastKind::Info, title, message, 3.0);
    }

    pub fn success(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.emit(ToastKind::Success, title, message, 3.5);
    }

    pub fn error_detailed(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.emit(ToastKind::Error, title, message, 12.0);
    }

    fn emit(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: impl Into<String>,
        seconds: f64,
    ) {
        let text = format!("{}\n{}", title.into(), message.into());
        self.toasts.add(Toast {
            kind,
            text: text.into(),
            options: ToastOptions::default()
                .duration_in_seconds(seconds)
                .show_progress(true),
            ..Toast::default()
        });
    }
}

impl Default for NotificationManager {
    fn default() -> Self {
        Self::new()
    }
}
