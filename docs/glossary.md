# Glossary

- **Voxel:** one grid cell, storing air or a material ID.
- **Material:** placeable solid block; sea water is scenery and not placeable.
- **Tick:** 1/60 second of game simulation; never a rendered frame.
- **Replay:** discrete engine commands in a deterministic order, independent of input timing or presentation.
- **Mesh revision:** increments on edits and restore so the client can reuse geometry during camera motion.
- **OCR1:** first version of the bounded local world snapshot: positions, velocity, angles, and material bytes.
