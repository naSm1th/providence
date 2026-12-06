// This file contains wrapper functions around rtnetlink to set and flush IP
// addresses on the network adapter.

use futures::TryStreamExt;
use rtnetlink::AddressMessageBuilder;

fn mask_to_prefix(mask: std::net::Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let prefix = bits.leading_ones() as u8;

    // Ensure mask bits are contiguous (e.g., no 0s followed by 1s)
    let expected = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };

    if bits == expected { Some(prefix) } else { None }
}

pub async fn set_ip_addr_on_iface(
    iface_name: impl Into<String>,
    ip_addr: std::net::Ipv4Addr,
    netmask: std::net::Ipv4Addr,
) -> Result<(), String> {
    let iface_name_string = iface_name.into();
    let Some(subnet_prefix) = mask_to_prefix(netmask) else {
        return Err("Failed to convert netmask to prefix.".to_string());
    };

    // build a default route to apply
    let route = rtnetlink::RouteMessageBuilder::<std::net::Ipv4Addr>::new()
        .destination_prefix(std::net::Ipv4Addr::UNSPECIFIED, 0)
        .gateway(ip_addr)
        .build();

    let (connection, handle, _) = rtnetlink::new_connection()
        .map_err(|_| "Failed to get rtnetlink connection".to_string())?;

    tokio::spawn(connection);

    let mut links = handle.link().get().match_name(&iface_name_string).execute();
    if let Some(link) = links.try_next().await.unwrap() {
        // first set the IP address
        handle
            .address()
            .add(
                link.header.index,
                std::net::IpAddr::V4(ip_addr),
                subnet_prefix,
            )
            .execute()
            .await
            .map_err(|_| format!("Failed to set ip address on iface {}", iface_name_string))?;

        // then create the default route (replacing it if it already exists)
        handle
            .route()
            .add(route)
            .replace()
            .execute()
            .await
            .map_err(|_| "Failed to set default route".to_string())?;
    } else {
        return Err(format!("iface with name {} not found", iface_name_string));
    }

    Ok(())
}

pub async fn flush_ip_addrs_on_iface(iface_name: impl Into<String>) -> Result<(), String> {
    // drop the IP addresses
    let (connection, handle, _) = rtnetlink::new_connection().unwrap();
    tokio::spawn(connection);
    let mut links = handle.link().get().match_name(iface_name).execute();
    if let Some(link) = links.try_next().await.unwrap() {
        let mut addresses = handle
            .address()
            .get()
            .set_link_index_filter(link.header.index)
            .execute();
        while let Some(msg) = addresses.try_next().await.unwrap() {
            // println!("{0:?}", msg.attributes);

            if let Some(address) = msg.attributes.iter().find_map(|item| match item {
                rtnetlink::packet_route::address::AddressAttribute::Address(addr) => Some(*addr),
                _ => None,
            }) {
                let message = match address {
                    std::net::IpAddr::V4(addr) => {
                        AddressMessageBuilder::<std::net::Ipv4Addr>::new()
                            .index(link.header.index)
                            .address(addr, msg.header.prefix_len)
                            .build()
                    }
                    std::net::IpAddr::V6(addr) => {
                        AddressMessageBuilder::<std::net::Ipv6Addr>::new()
                            .index(link.header.index)
                            .address(addr, msg.header.prefix_len)
                            .build()
                    }
                };
                handle
                    .address()
                    .del(message)
                    .execute()
                    .await
                    .map_err(|_| format!("Failed to flush IP address {}", address))?;
            };
        }
    }

    Ok(())
}
