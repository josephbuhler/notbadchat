//! Which addresses of a friend we are willing to contact. Their app chooses what it tells us, so we use only
//! the relays our own app came with. Any other one would learn this computer's IP address.
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMap, TransportAddr,
    address_lookup::{AddressLookup, AddressLookupBuilder, AddressLookupBuilderError, Error, Item},
    endpoint_info::{EndpointData, EndpointInfo},
};
use n0_future::{StreamExt, boxed::BoxStream};

const MAX_ADDRS: usize = 16;

/// `ip` is false for someone who hides theirs. `here` allows this computer's own addresses, for tests.
pub fn usable(mut a: EndpointAddr, relays: &RelayMap, ip: bool, here: bool) -> EndpointAddr {
    a.addrs.retain(|t| match t {
        TransportAddr::Relay(url) => relays.contains(url),
        TransportAddr::Ip(s) => {
            let own = s.ip().to_canonical();
            ip && (here || !(own.is_loopback() || own.is_unspecified() || own.is_multicast()))
        }
        _ => false,
    });
    while a.addrs.len() > MAX_ADDRS {
        a.addrs.pop_last();
    }
    a
}

/// A lookup service whose answers go through `usable`. What a friend publishes there is their choice too.
#[derive(Debug)]
pub struct Checked<T>(pub T, pub RelayMap);

#[derive(Debug)]
struct CheckedLookup<T>(T, RelayMap);

impl<T: AddressLookupBuilder> AddressLookupBuilder for Checked<T> {
    fn into_address_lookup(self, ep: &Endpoint) -> Result<impl AddressLookup, AddressLookupBuilderError> {
        Ok(CheckedLookup(self.0.into_address_lookup(ep)?, self.1))
    }
}

impl<T: AddressLookup> AddressLookup for CheckedLookup<T> {
    fn publish(&self, data: &EndpointData) {
        self.0.publish(data);
    }
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, Error>>> {
        let relays = self.1.clone();
        // An endpoint that hides its IP address has no socket for the others, so they do no harm here.
        Some(self.0.resolve(id)?.map(move |r| r.map(|i| checked(i, &relays))).boxed())
    }
}

fn checked(i: Item, relays: &RelayMap) -> Item {
    let (from, at) = (i.provenance(), i.last_updated());
    let a = usable(i.into_endpoint_addr(), relays, true, false);
    Item::new(EndpointInfo::from_parts(a.id, EndpointData::new(a.addrs.into_iter().collect())), from, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::{RelayUrl, SecretKey};

    #[test]
    fn only_our_relays_and_real_addresses_are_contacted() {
        let [ours, theirs] = ["https://ours.example", "https://theirs.example"].map(|u| u.parse::<RelayUrl>().unwrap());
        let map = RelayMap::from(ours.clone());
        let ip = |s: &str| TransportAddr::Ip(s.parse().unwrap());
        let mut a = EndpointAddr::new(SecretKey::generate().public());
        a.addrs.extend([TransportAddr::Relay(ours.clone()), TransportAddr::Relay(theirs), ip("127.0.0.1:1"), ip("[::ffff:127.0.0.1]:1"), ip("203.0.113.7:1")]);
        let looked_up = Item::new(EndpointInfo::from(a.clone()), "test", None);
        let good = [TransportAddr::Relay(ours.clone()), ip("203.0.113.7:1")];
        assert_eq!(usable(a.clone(), &map, true, false).addrs, good.clone().into());
        assert_eq!(checked(looked_up, &map).into_endpoint_addr().addrs, good.into());
        assert_eq!(usable(a.clone(), &map, false, true).addrs, [TransportAddr::Relay(ours)].into());
        a.addrs.extend((1..99).map(|p| ip(&format!("203.0.113.7:{p}"))));
        assert_eq!(usable(a, &map, true, false).addrs.len(), MAX_ADDRS);
    }
}
