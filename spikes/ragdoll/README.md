# Active ragdoll spike (Avian 0.8, Bevy 0.20.1)

An 11-bone, 10-joint capsule humanoid driven toward a target pose by PD torques.
The skeleton is one table (`SKELETON` in `src/lib.rs`). Balance and walking are out of scope.

## Run

```sh
export CARGO_BUILD_JOBS=8
cargo test                              # 3 pass, 2 FAIL (below), 1 ignored
cargo test -- --ignored                 # also runs the Avian swing-limit bug reproduction (fails)
cargo run --example report              # tick rate and substep comparison
cargo run --example shots -- pinned     # offscreen Vulkan, writes shots/pinned-*.png
cargo run --example shots -- free
```

## Verdict: go with Avian

It carries an active ragdoll: it tracks a pose, has weight, takes hits, recovers when pinned,
and never blew up in 3000 ticks. It needs its own drive code and a small joint-limit fix.
Jolt was **not** built or measured here. My unverified understanding is that Jolt's swing-twist
constraint ships motors and correct limits; switching would cost the Bevy-native integration.
Reconsider only if shoulder/hip limits or lying poses remain a problem after patching Avian.

## Results (60 and 120 Hz, 12 substeps)

Tolerances were set before the first run and have not been changed.

| Check | Tolerance | Result |
|---|---|---|
| Pinned, held pose | 0.10 rad | pass, 0.072 / 0.069 |
| Pinned, looping pose | 0.20 rad | pass, 0.099 / 0.090 |
| Pinned, torso hit 150 N s, recovers in 120 ticks | 0.10 rad | pass, 0.072 / 0.069; torso moved 9 cm |
| Limits, settled and after a hit: all but shoulder roll | 0.05 / 0.15 rad | pass |
| **Limits: shoulder twist after a hit, arms driven past the cone** | 0.15 rad | **FAIL, 0.44** |
| **Free pelvis on the floor, pose before and after a hit** | 0.25 rad | **FAIL, 0.40 to 0.43** |
| Free, looping, hits every 300 ticks, 3000 ticks at 60 Hz | finite, < 30 m/s, < 20 m, limits 0.15 | pass, 4.7 m/s, 2 m, 0.04 |
| Two runs in one process | bit identical | pass, 0 floats differ |

- **Twist failure:** an Avian limit-measure problem (below). Avian reads the twist as 0.99 rad
  (limit 1.0) while the swing-twist angle is 1.41.
- **Floor failure:** the ragdoll lies face down, the bent elbows point into the floor, and both
  forearms rest on it (contacts checked). The drive is too weak to push the body up. It returns
  to the same resting pose after a hit, but that pose is not the target.
- Changed during tuning: hinge gains, substeps (6 to 12), and the pinned hit, which was raised
  from 40 to 150 N s because 40 moved the torso only 1 cm against the 5 cm sanity check.
- Determinism was not tested across processes, thread counts or machines.

Screenshots (opened and inspected): pinned arm swings and knee bends, the hit knocking the
torso, head and right arm aside, the recovered pose, and the free ragdoll falling and lying.

## Limits found in Avian 0.8.0

1. **`SphericalJoint` has no motor.** Only revolute and prismatic joints do.
2. **Swing limit measures the wrong axis.** It compares `twist_axis.any_orthonormal_vector()`,
   so with the default `twist_axis = Y` the bone's swing is not bounded as a cone.
   Workaround used: `twist_axis = Z`, which makes that vector Y.
   The ignored test `avian_swing_limit_bounds_the_default_twist_axis` reproduces it: a limb
   swings to 1.48 rad past a 0.5 rad limit.
3. **Twist limit is distorted at large swing.** It projects the twist axes onto the plane normal
   to the averaged bone axis, which compresses the angle by about cos(swing/2).
4. **The revolute motor is much softer than its frequency says.** It scales by inertia about each
   body's centre, ignoring the lever arm to the joint. At 4 Hz the elbow hung 0.32 rad off
   target; hinges ask for 10 Hz to compensate (0.07 rad).
5. **A torque held for a whole tick is unstable here.** The first version applied PD torques in
   `FixedUpdate`, sized by the inertia of the whole limb: light bones spun up, errors passed
   1 rad and the free ragdoll left the scene at 350 m/s. The drive now runs in `SubstepSchedule`
   on `SolverBodies`.
6. `SubstepCount` is global, so the ragdoll's 12 substeps are paid by every body.

## Gains and tick rate

Recommended: **60 Hz with 12 substeps**, damping ratio 1.

| Joint | Drive | Frequency | Max torque (N m) |
|---|---|---|---|
| spine / neck / shoulder / hip | own PD | 4 Hz | 600 / 60 / 120 / 400 |
| elbow / knee | Avian motor | 10 Hz | 80 / 250 |

| Rate, substeps | Held / looping error | Lying: peak speed | Verdict |
|---|---|---|---|
| 30, 6 | 1.05 / 1.16 | 3.7 m/s | unstable |
| 60, 2 | 2.24 / 2.92 | 10 m/s | unstable |
| 60, 6 (Avian default) | 0.081 / 0.108 | 0.97 m/s | jitters on the floor |
| **60, 12** | 0.072 / 0.099 | 0.04 m/s | stable |
| 60, 20 | 0.069 / 0.096 | 0.03 m/s | little gain |
| 120, 6 | 0.072 / 0.094 | 0.05 m/s | same as 60, 12 |
| 120, 12 | 0.069 / 0.090 | 0.02 m/s | little gain |

Stability follows the substep length: 720 substeps per second is enough. 

### What the substeps cost

Measured by hand in the engine (December 2026, i7-14700F, headless, optimised dev build): milliseconds a tick, of the 16.7 that there are, for the whole engine with 40 boxes kept awake and ragdolls of 14 bodies, all awake.

| Ragdolls | Following, 6 substeps | 12 | Falling, 6 substeps | 12 |
|---|---|---|---|---|
| 0 | 0.4 | 0.5 | 0.4 | 0.5 |
| 1 | 0.5 | 0.7 | 0.6 | 0.7 |
| 5 | 0.8 | 1.0 | 1.0 | 1.3 |
| 20 | 1.5 | 2.2 | 2.1 | 3.1 |

The engine runs 12 only while a ragdoll is awake, and else Avian's 6. One that is animated or lies still costs neither.

## In the engine

`crates/engine/src/ragdoll.rs` is what became of this. Its muscles, and the ends of its joints, are its own and work on speeds in every substep; Avian's joints only hold the bones together, without limits. So the two faults above need no patch of Avian. A joint can go past its end for a moment under the weight of the whole body: a knee by up to 24 degrees in the tests, which is why its end is set at 125, and the others less. A blow makes one piece at most 6 m/s faster and passes the rest on to the piece above. Avian's continuous collision is only against what is `Static`: among kinematic bodies it stopped the limbs at the capsule of their own `Character`, and the muscles shook against it. Hands have no body of their own: no joint held them under that weight.

## Next, as it was after the spike

- Patch Avian's spherical limits (swing from the twist axis, true swing-twist angle).
- For lying or get-up poses, use a target that fits the floor, or blend the drive down on contact.
