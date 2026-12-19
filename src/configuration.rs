// This file manages runtime configuration of the providence daemon.
// Configuration is split into two categories:
//   1. Static configuration (generally configured for hardware; in embedded development this would
//      be persisted in a read-only partition).
//   2. Dynamic configuration (generally configured for a user's environment; in embedded
//      development this would be persisted in a writable partition).

#[derive(Debug, Clone)]
pub struct WifiAdapterConfig {
    pub adapter_name: String,
}

#[derive(Debug, Clone)]
pub enum ClientIpConfig {
    Dhcp,
    Manual {
        ip_addr: std::net::Ipv4Addr,
        subnet_mask: std::net::Ipv4Addr,
        default_gateway: std::net::Ipv4Addr,
        dns_servers: [std::net::Ipv4Addr; 2],
    },
}

#[derive(Debug, Clone)]
pub enum NetworkSecurityConfig {
    Open,
    WpaPsk { password: String },
    Wpa2Psk { password: String },
    Wpa3Psk { password: String },
}

#[derive(Debug, Clone)]
pub struct WifiClientConfig {
    network_name: String,
    network_security: NetworkSecurityConfig,
    network_ip_config: ClientIpConfig,
}

#[derive(Debug, Clone)]
pub struct ApIpConfig {
    pub ip_addr: std::net::Ipv4Addr,
    pub subnet_mask: std::net::Ipv4Addr,
    pub pool_start: std::net::Ipv4Addr,
    pub pool_end: std::net::Ipv4Addr,
}

#[derive(Debug, Clone)]
pub struct WifiApConfig {
    pub network_name: String,
    pub network_ip_config: ApIpConfig,
}
