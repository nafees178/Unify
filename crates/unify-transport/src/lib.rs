use bytes::BytesMut;
use rand::Rng;
use std::collections::VecDeque;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use unify_protocol::{encode_frame, try_decode_frame, v1, MAX_CONTROL_QUEUE, MAX_FRAME_BYTES};
use unify_types::{QosPriority, UnifyError};

/// Heartbeat defaults per §5.1.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(15);
pub const HEARTBEAT_TIMEOUT_MISSED: u32 = 3;

/// Compute bounded exponential backoff with jitter: 1, 2, 4, ... capped at 60s (§5.1).
pub fn reconnect_backoff(attempt: u32) -> Duration {
    let base_secs = (1u64 << attempt.min(6)).min(60);
    let jitter_ms: u64 = rand::thread_rng().gen_range(0..500);
    Duration::from_secs(base_secs) + Duration::from_millis(jitter_ms)
}

/// Bounded QoS outbound queue with reserved slots for critical stop/revoke frames (§5.1).
pub struct QosQueue {
    critical: VecDeque<v1::Envelope>,
    interactive: VecDeque<v1::Envelope>,
    state: VecDeque<v1::Envelope>,
    transfer: VecDeque<v1::Envelope>,
    background: VecDeque<v1::Envelope>,
    cap: usize,
    critical_reserve: usize,
}

impl QosQueue {
    pub fn new(cap: usize) -> Self {
        Self {
            critical: VecDeque::new(),
            interactive: VecDeque::new(),
            state: VecDeque::new(),
            transfer: VecDeque::new(),
            background: VecDeque::new(),
            cap: cap.max(16),
            critical_reserve: 16,
        }
    }

    pub fn default_control() -> Self {
        Self::new(MAX_CONTROL_QUEUE as usize)
    }

    pub fn len(&self) -> usize {
        self.critical.len()
            + self.interactive.len()
            + self.state.len()
            + self.transfer.len()
            + self.background.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn push(&mut self, priority: QosPriority, msg: v1::Envelope) -> Result<(), UnifyError> {
        if priority == QosPriority::CriticalControl {
            if self.critical.len() >= self.critical_reserve {
                return Err(UnifyError::Busy("critical control queue full".into()));
            }
            self.critical.push_back(msg);
            return Ok(());
        }

        if self.len() >= self.cap.saturating_sub(self.critical_reserve) {
            return Err(UnifyError::Busy("control queue capacity reached".into()));
        }
        match priority {
            QosPriority::CriticalControl => unreachable!(),
            QosPriority::InteractiveControl => self.interactive.push_back(msg),
            QosPriority::State => self.state.push_back(msg),
            QosPriority::ActiveTransfer => self.transfer.push_back(msg),
            QosPriority::Background => self.background.push_back(msg),
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<(QosPriority, v1::Envelope)> {
        if let Some(m) = self.critical.pop_front() {
            return Some((QosPriority::CriticalControl, m));
        }
        if let Some(m) = self.interactive.pop_front() {
            return Some((QosPriority::InteractiveControl, m));
        }
        if let Some(m) = self.state.pop_front() {
            return Some((QosPriority::State, m));
        }
        if let Some(m) = self.transfer.pop_front() {
            return Some((QosPriority::ActiveTransfer, m));
        }
        if let Some(m) = self.background.pop_front() {
            return Some((QosPriority::Background, m));
        }
        None
    }
}

/// Write a single length-prefixed protobuf envelope to an async stream.
pub async fn write_envelope<W: AsyncWrite + Unpin>(
    writer: &mut W,
    env: &v1::Envelope,
    max_frame_bytes: usize,
) -> Result<(), UnifyError> {
    let bytes = encode_frame(env, max_frame_bytes)?;
    writer
        .write_all(&bytes)
        .await
        .map_err(|e| UnifyError::TransientIo(format!("stream write failed: {e}")))?;
    writer
        .flush()
        .await
        .map_err(|e| UnifyError::TransientIo(format!("stream flush failed: {e}")))?;
    Ok(())
}

/// Read a single length-prefixed protobuf envelope from an async stream.
pub async fn read_envelope<R: AsyncRead + Unpin>(
    reader: &mut R,
    buf: &mut BytesMut,
    max_frame_bytes: usize,
) -> Result<v1::Envelope, UnifyError> {
    loop {
        if let Some(env) = try_decode_frame(buf, max_frame_bytes)? {
            return Ok(env);
        }
        let n = reader
            .read_buf(buf)
            .await
            .map_err(|e| UnifyError::TransientIo(format!("stream read failed: {e}")))?;
        if n == 0 {
            return Err(UnifyError::Offline("peer closed stream".into()));
        }
        if buf.len() > max_frame_bytes + 4 {
            return Err(UnifyError::InvalidArgument("receive buffer exceeded max frame".into()));
        }
    }
}

/// Send and receive envelopes over a duplex stream (convenience helper for tests and agents).
pub async fn send_and_recv_ping(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    env: &v1::Envelope,
) -> Result<v1::Envelope, UnifyError> {
    write_envelope(stream, env, MAX_FRAME_BYTES).await?;
    let mut buf = BytesMut::new();
    read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qos_queue_prioritizes_critical_control() {
        let mut q = QosQueue::new(32);
        let mk = |seq: u64| v1::Envelope {
            sequence: seq,
            protocol_major: 1,
            ..Default::default()
        };
        q.push(QosPriority::Background, mk(1)).unwrap();
        q.push(QosPriority::ActiveTransfer, mk(2)).unwrap();
        q.push(QosPriority::CriticalControl, mk(3)).unwrap();

        assert_eq!(q.pop().unwrap().1.sequence, 3);
        assert_eq!(q.pop().unwrap().1.sequence, 2);
        assert_eq!(q.pop().unwrap().1.sequence, 1);
    }

    #[tokio::test]
    async fn duplex_frame_exchange() {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let ping = v1::Envelope {
            protocol_major: 1,
            protocol_minor: 0,
            message_kind: v1::MessageKind::Ping as i32,
            payload: Some(v1::envelope::Payload::Ping(v1::Ping { nonce: 99 })),
            ..Default::default()
        };
        let handle = tokio::spawn(async move {
            let mut buf = BytesMut::new();
            let env = read_envelope(&mut b, &mut buf, MAX_FRAME_BYTES).await.unwrap();
            assert_eq!(env.message_kind, v1::MessageKind::Ping as i32);
            let pong = v1::Envelope {
                protocol_major: 1,
                protocol_minor: 0,
                message_kind: v1::MessageKind::Pong as i32,
                payload: Some(v1::envelope::Payload::Pong(v1::Pong { nonce: 99 })),
                ..Default::default()
            };
            write_envelope(&mut b, &pong, MAX_FRAME_BYTES).await.unwrap();
        });
        let resp = send_and_recv_ping(&mut a, &ping).await.unwrap();
        assert_eq!(resp.message_kind, v1::MessageKind::Pong as i32);
        handle.await.unwrap();
    }
}
