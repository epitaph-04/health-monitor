#[cfg(feature = "ssr")]
pub mod broadcast_actor {
    use crate::types::ServiceType;
    use crate::types::DependencyEntry;
    use crate::actors::storage_actor::storage::{StorageActor, StoreCheckResult};
    use actix::prelude::*;
    use log::info;
    use serde::{Deserialize, Serialize};
    use tokio::sync::broadcast;
    use crate::types::service_event::HealthCheckStatus;

    #[derive(Message, Serialize, Deserialize, Clone)]
    #[rtype(result = "()")]
    pub struct HealthCheckInfo {
        pub name: String,
        pub service_type: ServiceType,
        pub url: String,
        pub interval_seconds: u64,
        pub latest_status: HealthCheckStatus,
        pub historic_status: Vec<HealthCheckStatus>,
        #[serde(default)]
        pub group: Option<String>,
        #[serde(default)]
        pub depends_on: Vec<String>,
        #[serde(default)]
        pub dependencies: Vec<DependencyEntry>,
    }

    pub struct BroadcastActor {
        sender: broadcast::Sender<HealthCheckInfo>,
        storage: Option<Addr<StorageActor>>,
    }

    impl BroadcastActor {
        pub fn new(sender: broadcast::Sender<HealthCheckInfo>, storage: Option<Addr<StorageActor>>) -> Self {
            BroadcastActor { sender, storage }
        }
    }

    impl Actor for BroadcastActor {
        type Context = Context<Self>;

        fn started(&mut self, _ctx: &mut Self::Context) {
            info!("Broadcast actor started (storage={})", self.storage.is_some());
        }

        fn stopped(&mut self, _ctx: &mut Self::Context) {
            info!("Broadcast actor stopped");
        }
    }

    impl Handler<HealthCheckInfo> for BroadcastActor {
        type Result = ();

        fn handle(&mut self, msg: HealthCheckInfo, _ctx: &mut Context<Self>) -> Self::Result {
            if let Some(ref storage) = self.storage {
                storage.do_send(StoreCheckResult(msg.clone()));
            }
            self.sender.send(msg).ok();
        }
    }
}
