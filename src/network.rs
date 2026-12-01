// This file contains high-level network operations. It acts as a wrapper around lower-level
// operations contained in ap.rs (access point operations) and client.rs (wifi client operations).

mod ap;
mod client;
pub mod iwd_wrapper;

use crate::configuration;

pub enum Error {
    InvalidConfiguration,
    HardwareFailure,
    OperationFailure(String),
}

pub enum Mode {
    Idle,
    AccessPoint,
    Client,
}

pub enum ClientState {
    Connected,
    Disconnected,
}

pub enum State {
    Idle,
    AccessPoint,
    Client(ClientState),
}

#[derive(Debug)]
pub struct NetworkResult {
    network_name: String,
    network_security: configuration::NetworkSecurityConfig,
    signal_strength: i16,
    is_connected: bool,
}

pub struct NetworkState {
    // TODO: make this private once this wrapper is complete and main is cleaned up
    pub iwd_handle: crate::network::iwd_wrapper::IwdHandle,
    // TODO: make this private once this wrapper is complete and main is cleaned up
    pub mode: Mode,
}

impl NetworkState {
    pub async fn new(config: &configuration::WifiAdapterConfig) -> Result<Self, Error> {
        match crate::network::iwd_wrapper::get_iwd_connection_by_name(config.adapter_name.clone())
            .await
        {
            Ok(value) => Ok(Self {
                iwd_handle: value,
                mode: Mode::Idle,
            }),
            Err(_) => Err(Error::InvalidConfiguration),
        }
    }
}

// attempt to start in client mode
// returns:
// - success - connected
// - success - not yet connected
// - error - no configuration/invalid
pub async fn client_start(
    network_state: NetworkState,
    config: configuration::WifiClientConfig,
) -> Result<(), Error> {
    // TODO: implement client start
    Ok(())
}

// attempt to start in access point mode
// returns:
// - success - AP started
// - error - hardware failure?
pub async fn ap_start(
    network_state: NetworkState,
    config: configuration::WifiApConfig,
) -> Result<(), Error> {
    Ok(())
}

// shutdown access point or client
pub async fn shutdown(network_state: NetworkState) -> Result<(), Error> {
    // we must tear down the AP when we are done
    // we must get the AP from the session, which must be retrieved first
    let session = iwdrs::session::Session::new().await.unwrap();
    let access_points = session.access_points().await.unwrap();
    let access_point = match access_points.first() {
        Some(ap) => ap,
        _ => return Err(Error::OperationFailure("Failed to find AP".to_string())),
    };

    match access_point.stop().await {
        Ok(()) => println!("AP stopped."),
        Err(_) => return Err(Error::OperationFailure("Failed to stop AP".to_string())),
    }

    Ok(())
}

// scan for network (async blocks)
pub async fn scan_for_networks(network_state: &NetworkState) -> Result<Vec<NetworkResult>, Error> {
    match network_state.mode {
        Mode::AccessPoint => {
            let access_point = iwd_wrapper::get_first_access_point(&network_state.iwd_handle)
                .await
                .map_err(Error::OperationFailure)?;
            let raw_networks = iwd_wrapper::access_point_scan_for_networks(&access_point)
                .await
                .map_err(Error::OperationFailure)?
                .iter()
                .filter_map(|network| {
                    if let Some(int_strength) = network["SignalStrength"]
                        .split(" ")
                        .nth(1)
                        .and_then(|val| val.parse::<i16>().ok())
                        && let Some(security_type) = match network["Type"]
                            .trim()
                            .trim_matches('"')
                            .to_lowercase()
                            .as_str()
                        {
                            "psk" => Some(configuration::NetworkSecurityConfig::Psk {
                                password: "".to_string(),
                            }),
                            "open" => Some(configuration::NetworkSecurityConfig::Open),
                            _ => None,
                        }
                    {
                        return Some(NetworkResult {
                            network_name: network["Name"].clone().trim_matches('"').to_string(),
                            network_security: security_type,
                            signal_strength: int_strength,
                            is_connected: false,
                        });
                    }
                    None
                })
                .collect();
            Ok(raw_networks)
        }
        Mode::Client => {
            // TODO: implement this
            Ok(vec![])
        }
        Mode::Idle => Err(Error::InvalidConfiguration),
    }
}

// attempt connection to network
// returns:
// - success - connected to network
// - error - failed to connect
pub async fn attempt_connection(
    network_state: NetworkState,
    network: configuration::WifiClientConfig,
) -> Result<(), Error> {
    // TODO: implement client connection
    Ok(())
}

// get current operating mode and state
pub async fn get_state(network_state: NetworkState) -> Result<State, Error> {
    match network_state.mode {
        Mode::Idle => Ok(State::Idle),
        Mode::AccessPoint => Ok(State::AccessPoint),
        Mode::Client => {
            // client mode requires that we get the connection state
            // TODO: implement this
            Ok(State::Client(ClientState::Disconnected))
        }
    }
}
