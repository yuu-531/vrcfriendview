use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::{Duration, Instant},
};

use app_core::Event;
use domain::{EntityId, Kind};

pub struct AvatarReceiver {
    socket: UdpSocket,
    received_at: Option<Instant>,
}

impl AvatarReceiver {
    pub fn listen(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, port))?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            received_at: None,
        })
    }

    pub fn poll(&mut self) -> io::Result<Option<Event>> {
        let mut packet = [0; 2048];
        let mut update = None;
        for _ in 0..64 {
            match self.socket.recv_from(&mut packet) {
                Ok((length, _)) => {
                    if let Some(id) = avatar_id(&packet[..length]) {
                        update = Some(Event::AvatarConfirmed(id));
                        self.received_at = Some(Instant::now());
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                #[cfg(windows)]
                Err(error) if error.raw_os_error() == Some(10040) => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(update.or_else(|| self.expire(Instant::now())))
    }

    fn expire(&mut self, now: Instant) -> Option<Event> {
        if self
            .received_at
            .is_some_and(|time| now.duration_since(time) >= Duration::from_secs(60))
        {
            self.received_at = None;
            Some(Event::AvatarChanging)
        } else {
            None
        }
    }
}

fn avatar_id(mut packet: &[u8]) -> Option<EntityId> {
    if read_string(&mut packet)? != "/avatar/change" || read_string(&mut packet)? != ",s" {
        return None;
    }
    let id = super::entity(read_string(&mut packet)?, Kind::Avatar)?;
    packet.is_empty().then_some(id)
}

fn read_string<'a>(packet: &mut &'a [u8]) -> Option<&'a str> {
    let end = packet.iter().position(|&byte| byte == 0)?;
    let size = (end + 4) & !3;
    let (field, remainder) = packet.split_at_checked(size)?;
    if field[end..].iter().any(|&byte| byte != 0) {
        return None;
    }
    *packet = remainder;
    std::str::from_utf8(&field[..end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_osc_packets_and_expires_confirmation() {
        assert_eq!(
            avatar_id(b"/avatar/change\0\0,s\0\0avtr_sample\0"),
            EntityId::parse("avtr_sample")
        );
        assert!(avatar_id(b"/avatar/change\0\0,s\0\0usr_example\0").is_none());
        assert!(avatar_id(b"/avatar/change\0\0,s\0\0avtr_sample").is_none());
        let mut receiver = AvatarReceiver::listen(0).unwrap();
        let now = Instant::now();
        receiver.received_at = Some(now);
        assert_eq!(receiver.expire(now + Duration::from_secs(59)), None);
        assert_eq!(
            receiver.expire(now + Duration::from_secs(60)),
            Some(Event::AvatarChanging)
        );
        assert_eq!(receiver.expire(now + Duration::from_secs(61)), None);
    }
}
