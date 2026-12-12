use super::VaultService;
use gpui::Context;
use std::time::Instant;

#[cfg(test)]
use std::sync::atomic::Ordering;

impl VaultService {
    pub(super) fn start_scan(&mut self, cx: &mut Context<Self>) {
        self.scanning = true;
        cx.notify();
        let generation = self.generation;
        let host = self.host.clone();
        #[cfg(test)]
        let hold = self.scan_hold.clone();
        #[cfg(test)]
        let entered = self.scans_entered.clone();
        let work = cx.background_executor().spawn(async move {
            #[cfg(test)]
            {
                entered.fetch_add(1, Ordering::SeqCst);
                if let Some(hold) = hold {
                    let _ = hold.recv().await;
                }
            }
            host.scan()
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    this.scanning = false;
                    if !this.waiters.is_empty() {
                        this.start_scan(cx);
                    }
                    return;
                }
                this.scanning = false;
                if let Ok(snapshot) = &result {
                    this.snapshot = Some((snapshot.clone(), Instant::now()));
                }
                for waiter in std::mem::take(&mut this.waiters) {
                    let _ = waiter.try_send(result.clone());
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in super::super) fn invalidate(&mut self) {
        self.generation += 1;
        self.snapshot = None;
    }

    #[cfg(test)]
    pub(crate) fn hold_scans(&mut self) -> async_channel::Sender<()> {
        let (sender, receiver) = async_channel::unbounded();
        self.scan_hold = Some(receiver);
        sender
    }

    #[cfg(test)]
    pub(crate) fn scans_entered(&self) -> u64 {
        self.scans_entered.load(Ordering::SeqCst)
    }
}
