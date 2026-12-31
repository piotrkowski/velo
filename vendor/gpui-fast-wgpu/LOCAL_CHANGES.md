# Velo changes to gpui-fast-wgpu

Based on Longbridge's Apache-2.0 release 0.1.25 from crates.io, SHA-256
`036b7d51df29b6e61e51d9bc15ddf6bbbad5554f360170c100fc4acc31782c79`.

- src/emoji.rs shapes emoji clusters with Noto Color Emoji. cosmic-text's
  fallback order reaches DejaVu Sans and the text font first, which draw many
  emoji in black and white and take keycaps apart.
