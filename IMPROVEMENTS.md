# Future work

Ideas the owner wants tried later. Not scheduled; numbers are from research, not measured in Blitznir yet.
Source: `~/Dev/local-ai/work/research-20261211-perf-llm.md` (perf sweep 2026-12-11).

- **Parakeet on the GPU (try).** parakeet-rs >= 0.4 runs on Metal; its author claims 10.2 -> 2.4 s on an M3 with
  identical text. About 1 day of work. Catch: it shares the GPU with Splash (local LLM), so measure Blitznir latency
  while Splash is busy, not only when idle. Owner 2026-12-13: "add for future work to try".
- **Live preview: decode only the tail (research).** The preview re-decodes the whole segment every 0.35 s and already
  misses that tick on 10-20 s segments (0.59 / 1.18 s per pass). Idea: decode only the last 6-8 s and commit text once
  two passes agree on it (LocalAgreement, as in whisper-streaming). About 1-2 days. Owner 2026-12-13: "note as a
  future research option".
