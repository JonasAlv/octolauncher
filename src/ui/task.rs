use std::future::Future;
use std::pin::Pin;
use std::sync::mpsc::Sender;

use futures::channel::mpsc as fmpsc;
use futures::{Stream, StreamExt};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// Lightweight async task handle for `eframe`/`egui` running on `tokio`.
pub enum UiTask<M> {
    None,
    Done(M),
    Batch(Vec<UiTask<M>>),
    Perform(BoxFuture<M>),
    Stream(Pin<Box<dyn Stream<Item = M> + Send + 'static>>),
}

impl<M: Send + 'static> UiTask<M> {
    pub fn none() -> Self {
        Self::None
    }

    pub fn done(msg: M) -> Self {
        Self::Done(msg)
    }

    pub fn batch(tasks: impl IntoIterator<Item = Self>) -> Self {
        Self::Batch(tasks.into_iter().collect())
    }

    pub fn perform<F, T, Map>(fut: F, map: Map) -> Self
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
        Map: FnOnce(T) -> M + Send + 'static,
    {
        Self::Perform(Box::pin(async move { map(fut.await) }))
    }

    pub fn channel<F, Fut>(capacity: usize, f: F) -> Self
    where
        F: FnOnce(fmpsc::Sender<M>) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let (tx, rx) = fmpsc::channel(capacity.max(1));
        let fut = async move {
            f(tx).await;
        };
        let stream = futures::stream::once(async move {
            let _ = fut.await;
            None
        })
        .filter_map(|x| async move { x });
        // Run producer concurrently alongside draining rx.
        Self::Stream(Box::pin(futures::stream::select(rx, stream)))
    }

    pub fn execute(
        self,
        rt: &tokio::runtime::Runtime,
        tx: &Sender<M>,
        ctx: Option<&egui::Context>,
    ) {
        match self {
            Self::None => {}
            Self::Done(msg) => {
                let _ = tx.send(msg);
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }
            Self::Batch(tasks) => {
                for t in tasks {
                    t.execute(rt, tx, ctx);
                }
            }
            Self::Perform(fut) => {
                let tx = tx.clone();
                let ctx = ctx.cloned();
                rt.spawn(async move {
                    let msg = fut.await;
                    let _ = tx.send(msg);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                });
            }
            Self::Stream(mut stream) => {
                let tx = tx.clone();
                let ctx = ctx.cloned();
                rt.spawn(async move {
                    while let Some(msg) = stream.next().await {
                        if tx.send(msg).is_err() {
                            break;
                        }
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                    }
                });
            }
        }
    }
}

/// Convenience helper for streaming async events over `futures::channel::mpsc::Sender`.
pub fn stream_channel<M, F, Fut>(capacity: usize, f: F) -> UiTask<M>
where
    M: Send + 'static,
    F: FnOnce(fmpsc::Sender<M>) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    UiTask::channel(capacity, f)
}
