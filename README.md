# wssh
WebSocket to SSH
 

# Trying it out

```
cargo run -- -p <WS PORT> -a <SSH HOST> -d
```

# Configuration

- `-t`, `--token-rotation-period <SECONDS>`: period after which the session
  token is rotated, measured from the last activity received on the session
  (any `Ping`, `Run`, `Previous` or `Acknowledge` message restarts the
  countdown). The new token is delivered in `Pong` responses and only
  becomes effective once the client acknowledges it with an `Acknowledge`
  message. **Warning:** a client that keeps the session continuously busy
  can keep its token valid for as long as the session stays active, never
  reaching a quiet gap long enough to trigger rotation. Default: `300`. Use
  `0` to disable rotation.
