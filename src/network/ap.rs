// This file contains wifi access point operations.

use crate::configuration;

pub struct ApHandle {
    // TODO: implement me
}

pub async fn start_ap(config: &configuration::WifiApConfig) -> Result<ApHandle, String> {
    let mut wifi_setup = wifi_ctrl::sta::WifiSetup::new();
    wifi_setup.set_socket_path("/var/run/wpa_supplicant/wlan0");
    let broadcast = wifi_setup.get_broadcast_receiver();
    let requester = wifi_setup.get_request_client();
    let mut runtime = wifi_setup.complete();

    let (_runtime, _app, _broadcast) = tokio::join!(
        async move {
            if let Err(e) = runtime.run().await {
                println!("Error: {e}");
            }
        },
        app(requester),
        broadcast_listener(broadcast),
    );

    Ok(ApHandle {})
}

async fn app(requester: wifi_ctrl::sta::RequestClient) -> wifi_ctrl::Result {
    println!("Requesting scan");
    let scan = requester.get_scan().await?;
    println!("Scan complete");
    for scan in scan.iter() {
        println!("   {:?}", scan);
    }

    let networks = requester.get_networks().await?;
    println!("Known networks");
    for networks in networks.iter() {
        println!("   {:?}", networks);
    }
    println!("Shutting down");
    requester.shutdown().await?;
    Ok(())
}

async fn broadcast_listener(
    mut broadcast_receiver: wifi_ctrl::sta::BroadcastReceiver,
) -> wifi_ctrl::Result {
    while let Ok(broadcast) = broadcast_receiver.recv().await {
        println!("Broadcast: {:?}", broadcast);
    }
    Ok(())
}

pub async fn stop_ap(handle: &ApHandle) -> Result<(), String> {
    Ok(())
}
