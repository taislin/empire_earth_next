//! The relay's frames (`GET /v1/games/{gameId}/relay`, binary WebSocket messages): the lockstep byte streams,
//! unchanged, multiplexed by peer.
//!
//! A frame is `[u8 channel][u16 peer, big-endian][payload]`. Channel 0 carries the game stream (the LAN's TCP
//! 33334), 1 the transfer stream (33335), 2 control messages ([`Control`], JSON). The host's connection carries every
//! peer's streams, told apart by `peer`; a client's carries only its own, with `peer` its own number. Peer 0 is the
//! host ([`HOST_PEER`]).

use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The host's peer number.
pub const HOST_PEER: u16 = 0;

/// The header's length: channel and peer.
pub const HEADER_LEN: usize = 3;

/// The longest payload of one frame. A stream's bytes are cut into frames of at most this many.
pub const MAX_PAYLOAD: usize = 64 * 1024;

/// What a frame carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Channel {
    /// The lockstep game stream (TCP 33334 on a LAN).
    Game = 0,
    /// The transfer stream (TCP 33335 on a LAN).
    Transfer = 1,
    /// Relay control messages ([`Control`]).
    Control = 2,
}

impl TryFrom<u8> for Channel {
    type Error = FrameError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Game),
            1 => Ok(Self::Transfer),
            2 => Ok(Self::Control),
            other => Err(FrameError::UnknownChannel(other)),
        }
    }
}

/// A relay control message: the payload of a control frame (channel 2), as JSON. The frame's peer is the peer the
/// message is about (for keepAlive: the sender's own number).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
#[schema(as = RelayControl)]
pub enum Control {
    /// A peer connected (sent to the host).
    PeerJoined,
    /// A peer's connection ended (sent to the host; to a client about the host).
    PeerLeft,
    /// Keeps an idle connection open (either way).
    KeepAlive,
}

/// A frame that cannot be decoded or encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// Shorter than the header.
    Truncated(usize),
    /// A channel other than 0, 1, 2.
    UnknownChannel(u8),
    /// A payload longer than [`MAX_PAYLOAD`].
    TooLarge(usize),
    /// A control frame whose payload is not a [`Control`] message.
    BadControl(String),
    /// [`Frame::control_message`] on a frame of another channel.
    NotControl(Channel),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated(length) => write!(f, "relay frame of {length} bytes, shorter than its header"),
            Self::UnknownChannel(channel) => write!(f, "relay frame on unknown channel {channel}"),
            Self::TooLarge(length) => write!(f, "relay payload of {length} bytes, over {MAX_PAYLOAD}"),
            Self::BadControl(error) => write!(f, "relay control message: {error}"),
            Self::NotControl(channel) => write!(f, "relay frame on {channel:?}, not the control channel"),
        }
    }
}

impl std::error::Error for FrameError {}

/// One relay frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub channel: Channel,
    pub peer: u16,
    pub payload: Vec<u8>,
}

impl Frame {
    /// A frame of stream bytes or of an encoded control message.
    pub fn new(channel: Channel, peer: u16, payload: Vec<u8>) -> Self {
        Self { channel, peer, payload }
    }

    /// A control frame about `peer`.
    pub fn control(peer: u16, message: Control) -> Self {
        let payload = serde_json::to_vec(&message).expect("a control message always serializes");
        Self::new(Channel::Control, peer, payload)
    }

    /// The control message of a [`Channel::Control`] frame.
    pub fn control_message(&self) -> Result<Control, FrameError> {
        if self.channel != Channel::Control {
            return Err(FrameError::NotControl(self.channel));
        }
        serde_json::from_slice(&self.payload).map_err(|error| FrameError::BadControl(error.to_string()))
    }

    /// The frame's bytes, appended to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), FrameError> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(FrameError::TooLarge(self.payload.len()));
        }
        out.reserve(HEADER_LEN + self.payload.len());
        out.push(self.channel as u8);
        out.extend_from_slice(&self.peer.to_be_bytes());
        out.extend_from_slice(&self.payload);
        Ok(())
    }

    /// The frame's bytes (one binary WebSocket message).
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }

    /// The frame in one binary WebSocket message.
    pub fn decode(message: &[u8]) -> Result<Self, FrameError> {
        let Some((&[channel, high, low], payload)) = message.split_first_chunk::<HEADER_LEN>() else {
            return Err(FrameError::Truncated(message.len()));
        };
        if payload.len() > MAX_PAYLOAD {
            return Err(FrameError::TooLarge(payload.len()));
        }
        Ok(Self::new(Channel::try_from(channel)?, u16::from_be_bytes([high, low]), payload.to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_channel_then_big_endian_peer() {
        let frame = Frame::new(Channel::Transfer, 0x0102, vec![9, 8, 7]);
        assert_eq!(frame.encode().unwrap(), [1, 0x01, 0x02, 9, 8, 7]);
        assert_eq!(Frame::new(Channel::Game, HOST_PEER, vec![]).encode().unwrap(), [0, 0, 0]);
    }

    #[test]
    fn frames_round_trip() {
        for channel in [Channel::Game, Channel::Transfer, Channel::Control] {
            for peer in [0, 1, 7, 255, 256, u16::MAX] {
                for payload in [vec![], vec![0u8], (0..=255).collect(), vec![0xAA; MAX_PAYLOAD]] {
                    let frame = Frame::new(channel, peer, payload);
                    assert_eq!(Frame::decode(&frame.encode().unwrap()).unwrap(), frame);
                }
            }
        }
    }

    #[test]
    fn encode_into_appends() {
        let mut out = vec![0xFF];
        Frame::new(Channel::Game, 3, vec![1]).encode_into(&mut out).unwrap();
        assert_eq!(out, [0xFF, 0, 0, 3, 1]);
    }

    #[test]
    fn bad_frames() {
        assert_eq!(Frame::decode(&[]), Err(FrameError::Truncated(0)));
        assert_eq!(Frame::decode(&[0, 1]), Err(FrameError::Truncated(2)));
        assert_eq!(Frame::decode(&[3, 0, 0]), Err(FrameError::UnknownChannel(3)));
        let mut big = vec![0, 0, 1];
        big.resize(HEADER_LEN + MAX_PAYLOAD + 1, 0);
        assert_eq!(Frame::decode(&big), Err(FrameError::TooLarge(MAX_PAYLOAD + 1)));
        assert_eq!(
            Frame::new(Channel::Game, 1, vec![0; MAX_PAYLOAD + 1]).encode(),
            Err(FrameError::TooLarge(MAX_PAYLOAD + 1))
        );
    }

    #[test]
    fn control_messages() {
        for (message, json) in [
            (Control::PeerJoined, r#"{"type":"peerJoined"}"#),
            (Control::PeerLeft, r#"{"type":"peerLeft"}"#),
            (Control::KeepAlive, r#"{"type":"keepAlive"}"#),
        ] {
            let frame = Frame::control(5, message);
            assert_eq!((frame.channel, frame.peer), (Channel::Control, 5));
            assert_eq!(frame.payload, json.as_bytes());
            let decoded = Frame::decode(&frame.encode().unwrap()).unwrap();
            assert_eq!(decoded.control_message(), Ok(message));
        }
        assert!(matches!(
            Frame::new(Channel::Control, 1, b"{\"type\":\"reboot\"}".to_vec()).control_message(),
            Err(FrameError::BadControl(_))
        ));
        assert_eq!(
            Frame::new(Channel::Game, 1, b"{}".to_vec()).control_message(),
            Err(FrameError::NotControl(Channel::Game))
        );
    }
}
