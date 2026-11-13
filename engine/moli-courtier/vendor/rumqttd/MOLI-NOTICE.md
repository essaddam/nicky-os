# rumqttd0.20.0 local copy

Source: crates.io rumqttd0.20.0, repository https://github.com/bytebeamio/rumqtt, Apache-2.0. Upstream Cargo.toml.orig and VCS identity preserved; local normalized-manifest changes are listed below. LICENSE contains the Apache-2.0 text.

Moli changes: owned router stop/join with bounded receive wakeup; bounded local try_push with failed admission leaving no queued packet. Original inventory and exact delta are captured in the #115 author artifacts. No upstream tests or measurements are transferred to this copy. External upstream TCP/TLS/WS servers are not started by Moli.

Workspace integration (#149): the empty nested workspace is removed. The
upstream default `rumqttd.toml` is restored byte for byte from the cached
0.20.0 crate (SHA-256
`bc5168a75ff8aa5b549bf9a8b11d95555949fc5e9f38aa51953b96f6245f9eb6`)
so its binary target compiles. Channel failures retain their complete unsent
events in boxes, allocated only on failure. Unused private router/timer types
are removed; explicit lifetimes, an owned-router type alias, `mem::take` and
equivalent match/format fixes satisfy the current compiler and Clippy.
The public author label remains `tekjar`; the email address is omitted from
the normalized manifest and CLI metadata to meet the repository's data rules.

The upstream local-link unit test keeps its 1000 connections, 100 messages per
connection and notification/buffer assertions. It now uses 16 scoped, joined
writers instead of 1000 detached OS threads to fit the 512-PID validation
container. This does not qualify 1000 simultaneous OS writers or production
performance; the change remains part of the integration review.

Incident recovery (#144): local LinkError exposes a typed backpressure predicate
for BoundedIngress and a full router wakeup queue. Moli's TCP bridge can wait
within its fixed admission deadline instead of closing a healthy peer. Refused
enqueues still leave no packet behind; disconnected channels are not retried.
