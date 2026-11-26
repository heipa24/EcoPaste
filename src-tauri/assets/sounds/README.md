# Copy sound assets

- `copy.mp3`: EcoPaste's original, default copy-success sound.
- `opencode/`: 45 optional sound effects from the opencode project. See
  `opencode/README.md` and `opencode/LICENSE` for provenance and license terms.

The `opencode` files are embedded into the binary with `include_bytes!` and are
not loaded from disk at runtime.
