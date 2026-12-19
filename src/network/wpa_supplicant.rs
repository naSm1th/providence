// This file contains wifi access point operations.

use crate::configuration;

enum WpaSupplicantNetworkMode {
    Station,
    AccessPoint,
}

impl WpaSupplicantNetworkMode {
    fn to_num(&self) -> usize {
        match self {
            WpaSupplicantNetworkMode::Station => 0,
            WpaSupplicantNetworkMode::AccessPoint => 2,
        }
    }
}

fn make_set_network_mode_string(
    network_id: usize,
    network_mode: WpaSupplicantNetworkMode,
) -> String {
    format!("SET_NETWORK {} mode {}", network_id, network_mode.to_num())
}

fn make_set_network_frequency_string(network_id: usize, frequency: usize) -> String {
    format!("SET_NETWORK {} frequency {}", network_id, frequency)
}

fn make_enable_disable_network_string(network_id: usize, enable: bool) -> String {
    format!(
        "{}_NETWORK {}",
        if enable { "ENABLE" } else { "DISABLE" },
        network_id
    )
}

#[derive(Debug, Clone)]
enum OperatingMode {
    Idle,
    AccessPoint { network_id: usize },
    Station(configuration::WifiClientConfig),
}

struct InternalHandle {
    client: wifi_ctrl::sta::RequestClient,
    receiver: wifi_ctrl::sta::BroadcastReceiver,
    runtime_join_handle: tokio::task::JoinHandle<()>,
    mode: OperatingMode,
}

enum WpaState {
    Idle,
    Connected(InternalHandle),
}

pub struct Handle {
    state: WpaState,
}

pub async fn connect_to_daemon(path: impl Into<String>) -> Result<Handle, String> {
    let path_string = path.into();
    let mut wifi_setup = wifi_ctrl::sta::WifiSetup::new();
    wifi_setup.set_socket_path(&path_string);
    let client = wifi_setup.get_request_client();
    let receiver = wifi_setup.get_broadcast_receiver();
    let mut runtime = wifi_setup.complete();

    Ok(Handle {
        state: WpaState::Connected(InternalHandle {
            client,
            receiver,
            runtime_join_handle: tokio::spawn(async move {
                if let Err(e) = runtime.run().await {
                    println!("Error: {e}");
                }
            }),
            mode: OperatingMode::Idle,
        }),
    })
}

pub async fn disconnect_from_daemon(handle: &mut Handle) -> Result<(), String> {
    match &handle.state {
        // if we're already disconnected then do nothing
        WpaState::Idle => Ok(()),
        WpaState::Connected(internal_handle) => {
            // this is where we need to shut everything down
            // ensure we are not in an active AP or Station mode
            if !matches!(internal_handle.mode, OperatingMode::Idle) {
                return Err("Cannot disconnect with an AP or Station active.".to_string());
            }
            // otherwise, shutdown here
            internal_handle
                .client
                .shutdown()
                .await
                .map_err(|_| "Could not shut down client".to_string())?;
            internal_handle.runtime_join_handle.abort_handle().abort();
            handle.state = WpaState::Idle;
            Ok(())
        }
    }
}

pub async fn start_ap(
    handle: &mut Handle,
    config: &configuration::WifiApConfig,
) -> Result<(), String> {
    // first, make sure we're connected to wpa_supplicant
    match &mut handle.state {
        WpaState::Idle => Err("Not connected to wpa_supplicant".to_string()),
        WpaState::Connected(internal_handle) => {
            match &internal_handle.mode {
                OperatingMode::AccessPoint { .. } => {
                    Err("Access point already active.".to_string())
                }
                OperatingMode::Station(_) => Err("Station already active.".to_string()),
                OperatingMode::Idle => {
                    // add_network (store network number as num)
                    println!("Adding network");
                    let network_id = internal_handle
                        .client
                        .add_network()
                        .await
                        .map_err(|_| "Failed to add network".to_string())?;
                    println!("Network added with ID {}", network_id);

                    // SET_NETWORK num ssid "Amtrak tracker setup"
                    if internal_handle
                        .client
                        .set_network_ssid(network_id, config.network_name.clone())
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to set network name".to_string());
                    };

                    // SET_NETWORK num mode 2
                    if internal_handle
                        .client
                        .send_custom(make_set_network_mode_string(
                            network_id,
                            WpaSupplicantNetworkMode::AccessPoint,
                        ))
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to set network mode".to_string());
                    }

                    // SET_NETWORK num key_mgmt NONE
                    if internal_handle
                        .client
                        .set_network_keymgmt(network_id, wifi_ctrl::sta::KeyMgmt::None)
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to set network security mode".to_string());
                    }

                    // SET_NETWORK num frequency 2412
                    if internal_handle
                        .client
                        .send_custom(make_set_network_frequency_string(network_id, 2412))
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to set network frequency".to_string());
                    }

                    // ENABLE_NETWORK num
                    if internal_handle
                        .client
                        .send_custom(make_enable_disable_network_string(network_id, true))
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to enable network".to_string());
                    }

                    // SELECT_NETWORK num
                    if internal_handle
                        .client
                        .select_network(network_id)
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(network_id).await;
                        return Err("Failed to select network".to_string());
                    }

                    // now update state
                    internal_handle.mode = OperatingMode::AccessPoint { network_id };
                    Ok(())
                }
            }
        }
    }
}

pub async fn stop_ap(handle: &mut Handle) -> Result<(), String> {
    match &mut handle.state {
        WpaState::Idle => Err("Not connected to wpa_supplicant".to_string()),
        WpaState::Connected(internal_handle) => {
            match &internal_handle.mode {
                OperatingMode::AccessPoint { network_id } => {
                    // this is where we need to shut everything down
                    // DISABLE_NETWORK num
                    if internal_handle
                        .client
                        .send_custom(make_enable_disable_network_string(*network_id, false))
                        .await
                        .is_err()
                    {
                        let _ = internal_handle.client.remove_network(*network_id).await;
                        return Err("Failed to disable network".to_string());
                    }

                    // REMOVE_NETWORK num
                    internal_handle
                        .client
                        .remove_network(*network_id)
                        .await
                        .map_err(|_| "Failed to remove network".to_string())?;

                    // now update state
                    internal_handle.mode = OperatingMode::Idle;
                    Ok(())
                }
                OperatingMode::Station(_) => Err("Station already active.".to_string()),
                OperatingMode::Idle => Err("Access point not active.".to_string()),
            }
        }
    }
}

pub enum OperatingState {
    Disconnected,
    Idle,
    Ap,
    StationDisconnected,
    StationConnected,
}

pub fn get_operating_state(handle: &Handle) -> OperatingState {
    match &handle.state {
        WpaState::Idle => OperatingState::Disconnected,
        WpaState::Connected(internal_handle) => match internal_handle.mode {
            OperatingMode::Idle => OperatingState::Idle,
            OperatingMode::AccessPoint { .. } => OperatingState::Ap,
            OperatingMode::Station(_) => {
                // TODO: implement this once station mode is implemented
                OperatingState::StationDisconnected
            }
        },
    }
}

pub async fn scan_for_networks(
    handle: &Handle,
) -> Result<std::sync::Arc<Vec<wifi_ctrl::sta::ScanResult>>, String> {
    match &handle.state {
        WpaState::Idle => Err("Not connected to wpa_supplicant".to_string()),
        WpaState::Connected(internal_handle) => {
            // scan for networks, returning the result
            internal_handle
                .client
                .get_scan()
                .await
                .map_err(|_| "Failed to scan for networks".to_string())
        }
    }
}
