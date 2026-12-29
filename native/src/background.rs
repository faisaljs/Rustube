//! Run short network jobs off the UI thread. Editing a link or disabling
//! updates drops its worker, including the outstanding request.
use eframe::egui::Context;
use std::sync::mpsc::{self, TryRecvError};
use tokio::sync::oneshot;

pub struct Worker<T> {
    result: mpsc::Receiver<T>,
    _cancel: oneshot::Sender<()>,
}

impl<T: Send + 'static> Worker<T> {
    pub fn start(ctx: &Context, task: impl Future<Output = T> + Send + 'static) -> Self {
        let ctx = ctx.clone();
        let (send, result) = mpsc::channel();
        let (cancel, stop) = oneshot::channel();
        let _ = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(async {
                        tokio::select! {
                            value = task => { let _ = send.send(value); }
                            _ = stop => {}
                        }
                    });
                }
                drop(send);
                ctx.request_repaint();
            });
        Self {
            result,
            _cancel: cancel,
        }
    }

    pub fn poll(&self) -> Result<T, TryRecvError> {
        self.result.try_recv()
    }
}
