//! crworld.dll: the in-game world editor. It runs inside the Editor copy's game.exe only, never in the RE install.
//! re-tools/viewerpatch.py loads it and calls cw_init, cw_msg, cw_frame, cw_draw3d and cw_draw2d.
pub mod bridge;
pub mod cam;
pub mod gizmo;
pub mod grid;
pub mod icons;
pub mod import;
pub mod junction;
pub mod objfile;
pub mod pak;
pub mod roadmesh;
pub mod terrain;
pub mod ui;

#[cfg(target_arch = "x86")]
mod game;
