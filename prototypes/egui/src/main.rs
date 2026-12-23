//! GUI prototype with egui (devlog P01, M0).
//! Usage: modan3-proto-egui [mesh.obj] [--tab N] [--self-test DIR]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scene;
mod self_test;
mod shapes;

use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};
use glam::Vec3;
use modan3_core::efa::{Efa, Normalization};
use modan3_core::mesh::Mesh;
use modan3_core::pca::Pca;
use modan3_core::shape::Points;
use modan3_core::{curve, procrustes, tps};

const TPS: &str = include_str!("../../../crates/modan3-core/tests/fixtures/phacops_flat.tps");
const TABS: [&str; 4] = ["2D 윤곽", "3D 메시", "표", "형상 공간"];

fn main() -> eframe::Result {
    let mut mesh = shapes::sphere(64);
    let mut tab = 0;
    let mut self_test = None;
    let mut notice = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--tab" {
            tab = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        } else if arg == "--self-test" {
            let dir = args.next().unwrap_or_else(|| ".".to_owned());
            self_test = Some(self_test::SelfTest::new(dir.into()));
        } else {
            let loaded = std::fs::read(&arg)
                .map_err(|e| e.to_string())
                .and_then(|b| {
                    Mesh::from_obj(&String::from_utf8_lossy(&b)).map_err(|e| e.to_string())
                })
                .and_then(|m| {
                    if scene::fits(&m) {
                        Ok(m)
                    } else {
                        Err("the mesh is too large for this prototype".to_owned())
                    }
                });
            match loaded {
                Ok(m) => mesh = shapes::fit(&m),
                // Shown in the window: on Windows nobody sees what a program prints.
                Err(e) => {
                    notice = Some(format!("{arg}: {e}"));
                    tab = 1;
                }
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Modan3 prototype (egui)",
        options,
        Box::new(move |cc| {
            let state = cc
                .wgpu_render_state
                .as_ref()
                .ok_or("wgpu is not available")?;
            if self_test.is_some() {
                println!("{:?}", state.adapter.get_info());
            }
            Ok(Box::new(App {
                tab,
                self_test,
                notice,
                outline: Outline::default(),
                scene: scene::Scene::new(state, &mesh),
                mesh,
                camera: scene::Camera::default(),
                views: Default::default(),
                landmarks: Vec::new(),
                rows: (1..=300)
                    .map(|i| {
                        [
                            format!("표본 {i:03}"),
                            format!("삼엽충 {}", i % 5),
                            String::new(),
                        ]
                    })
                    .collect(),
                selected: Default::default(),
                pca: scores()?,
            }))
        }),
    )
}

fn scores() -> Result<Pca, modan3_core::Error> {
    let shapes: Vec<Points> = tps::parse(TPS)?.into_iter().map(|s| s.landmarks).collect();
    Pca::fit(&procrustes::gpa(&shapes)?.shape_matrix()?)
}

struct Outline {
    points: Vec<Pos2>,
    dragged: Option<usize>,
    semi_landmarks: usize,
    harmonics: usize,
}

impl Default for Outline {
    fn default() -> Self {
        let points = (0..14)
            .map(|i| {
                let t = i as f32 * std::f32::consts::TAU / 14.0;
                let r = 170.0 + 50.0 * (3.0 * t).sin() + 25.0 * (2.0 * t).cos();
                Pos2::new(400.0 + 1.4 * r * t.cos(), 300.0 + r * t.sin())
            })
            .collect();
        Self {
            points,
            dragged: None,
            semi_landmarks: 40,
            harmonics: 6,
        }
    }
}

struct App {
    tab: usize,
    self_test: Option<self_test::SelfTest>,
    /// Why the file given at the start could not be opened.
    notice: Option<String>,
    outline: Outline,
    mesh: Mesh,
    scene: scene::Scene,
    camera: scene::Camera,
    views: [scene::View; 4],
    landmarks: Vec<Vec3>,
    rows: Vec<[String; 3]>,
    selected: std::collections::BTreeSet<usize>,
    pca: Pca,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in TABS.iter().enumerate() {
                    ui.selectable_value(&mut self.tab, i, *name);
                }
            });
        });
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            0 => self.outline.show(ui),
            1 => self.mesh_views(ui, frame),
            2 => self.table(ui),
            _ => self.shape_space(ui),
        });
        if let Some(test) = &mut self.self_test {
            test.step(ui.ctx(), &mut self.tab, TABS.len());
        }
    }
}

impl Outline {
    fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.semi_landmarks, 3..=200).text("준랜드마크"));
            ui.add(egui::Slider::new(&mut self.harmonics, 1..=40).text("하모닉"));
            if ui.button("지우기").clicked() {
                self.points.clear();
            }
            ui.label("클릭: 점 추가, 끌기: 이동, 오른쪽 클릭: 삭제");
        });
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(24));
        let origin = rect.min.to_vec2();

        let near = |points: &[Pos2], at: Pos2| {
            let i = (0..points.len())
                .min_by(|&a, &b| points[a].distance(at).total_cmp(&points[b].distance(at)))?;
            (points[i].distance(at) < 10.0).then_some(i)
        };
        if let Some(at) = response.interact_pointer_pos().map(|p| p - origin) {
            if response.drag_started() {
                let start = ui
                    .input(|i| i.pointer.press_origin())
                    .map_or(at, |p| p - origin);
                self.dragged = near(&self.points, start);
            }
            if let Some(i) = self.dragged {
                self.points[i] = at;
            }
            if response.clicked() && near(&self.points, at).is_none() {
                self.points.push(at);
            }
            if response.secondary_clicked()
                && let Some(i) = near(&self.points, at)
            {
                self.points.remove(i);
            }
        }
        if response.drag_stopped() {
            self.dragged = None;
        }

        let line = |points: Vec<Pos2>, stroke: Stroke| {
            painter.add(egui::Shape::closed_line(points, stroke));
        };
        let shown: Vec<Pos2> = self.points.iter().map(|p| *p + origin).collect();
        line(shown.clone(), Stroke::new(1.0, Color32::GRAY));
        match self.derived() {
            Ok((semi, drawn)) => {
                line(
                    drawn.iter().map(|p| *p + origin).collect(),
                    Stroke::new(2.5, Color32::from_rgb(90, 170, 255)),
                );
                for p in semi {
                    painter.circle_filled(p + origin, 3.0, Color32::YELLOW);
                }
            }
            Err(e) => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    e.to_string(),
                    egui::FontId::proportional(16.0),
                    Color32::LIGHT_RED,
                );
            }
        }
        for p in shown {
            painter.circle(
                p,
                5.0,
                Color32::from_rgb(230, 80, 60),
                Stroke::new(1.0, Color32::WHITE),
            );
        }
    }

    /// Semi-landmarks and the outline redrawn from its Fourier coefficients.
    fn derived(&self) -> modan3_core::Result<(Vec<Pos2>, Vec<Pos2>)> {
        let coords = self
            .points
            .iter()
            .flat_map(|p| [f64::from(p.x), f64::from(p.y)])
            .collect();
        let trace = Points::new(2, coords)?;
        let efa = Efa::from_outline(&trace, self.harmonics)?.normalized(Normalization::None)?;
        let semi = curve::resample(&trace, self.semi_landmarks, true)?;
        // The coefficients drop the position; put the drawing back on the trace.
        let even = curve::resample(&trace, 720, true)?.centroid();
        let shift = Vec2::new(even[0] as f32, even[1] as f32);
        let pos = |p: &[f64]| Pos2::new(p[0] as f32, p[1] as f32);
        Ok((
            semi.iter().map(pos).collect(),
            efa.outline(360)?.iter().map(|p| pos(p) + shift).collect(),
        ))
    }
}

impl App {
    fn mesh_views(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let Some(state) = frame.wgpu_render_state() else {
            return;
        };
        if let Some(notice) = &self.notice {
            ui.colored_label(ui.visuals().error_fg_color, notice);
        }
        ui.horizontal(|ui| {
            ui.label(format!(
                "삼각형 {}개, 랜드마크 {}개. 끌기: 회전, 휠: 확대, 가운데 끌기: 이동, 클릭: 랜드마크",
                self.scene.triangles,
                self.landmarks.len()
            ));
            if ui.button("지우기").clicked() {
                self.landmarks.clear();
            }
        });
        let gap = 4.0;
        let area = ui.available_size();
        let size = ((area - Vec2::splat(gap)) / 2.0).max(Vec2::splat(16.0));
        let corner = ui.cursor().min;
        let colors = [
            [0.75, 0.7, 0.6],
            [0.5, 0.7, 0.85],
            [0.6, 0.8, 0.55],
            [0.8, 0.6, 0.75],
        ];
        for (i, view) in self.views.iter_mut().enumerate() {
            let offset = Vec2::new((i % 2) as f32, (i / 2) as f32) * (size + Vec2::splat(gap));
            let rect = egui::Rect::from_min_size(corner + offset, size);
            let response = ui.interact(rect, ui.scope_id().with(i), Sense::click_and_drag());
            if response.dragged_by(egui::PointerButton::Primary) {
                self.camera.drag(response.drag_delta(), size);
            }
            if response.dragged_by(egui::PointerButton::Middle) {
                self.camera.pan += response.drag_delta();
            }
            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                self.camera.zoom = (self.camera.zoom * (scroll * 0.004).exp()).clamp(0.1, 40.0);
            }
            if response.clicked()
                && let Some(at) = response.interact_pointer_pos()
            {
                let (origin, direction) = self.camera.ray(at - rect.min, size);
                let hit = self.mesh.pick(
                    origin.to_array().map(f64::from),
                    direction.to_array().map(f64::from),
                );
                if let Some(hit) = hit {
                    self.landmarks
                        .push(Vec3::from_array(hit.point.map(|v| v as f32)));
                }
            }
            let scale = ui.pixels_per_point();
            let pixels = [size.x, size.y].map(|v| ((v * scale).round() as u32).clamp(1, 8192));
            let id = self.scene.render(
                state,
                view,
                &self.camera,
                size,
                pixels,
                colors[i],
                &self.landmarks,
            );
            let uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(id, rect, uv, Color32::WHITE);
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        ui.label(format!(
            "{}행 선택. 번호를 클릭하면 선택, 칸을 클릭하면 편집",
            self.selected.len()
        ));
        TableBuilder::new(ui)
            .striped(true)
            .column(Column::exact(60.0))
            .columns(Column::initial(240.0).resizable(true), 2)
            .column(Column::remainder())
            .header(22.0, |mut header| {
                for name in ["번호", "이름", "종", "메모"] {
                    header.col(|ui| {
                        ui.strong(name);
                    });
                }
            })
            .body(|body| {
                body.rows(24.0, self.rows.len(), |mut row| {
                    let i = row.index();
                    row.set_selected(self.selected.contains(&i));
                    row.col(|ui| {
                        if ui.selectable_label(false, (i + 1).to_string()).clicked()
                            && !self.selected.remove(&i)
                        {
                            self.selected.insert(i);
                        }
                    });
                    for cell in &mut self.rows[i] {
                        row.col(|ui| {
                            ui.add(egui::TextEdit::singleline(cell).desired_width(f32::INFINITY));
                        });
                    }
                });
            });
    }

    fn shape_space(&self, ui: &mut egui::Ui) {
        let label = |i: usize| format!("PC{} ({:.1}%)", i + 1, self.pca.explained[i] * 100.0);
        egui_plot::Plot::new("pca")
            .data_aspect(1.0)
            .x_axis_label(label(0))
            .y_axis_label(label(1))
            .show(ui, |plot| {
                let points: Vec<[f64; 2]> = self.pca.scores.iter().map(|s| [s[0], s[1]]).collect();
                plot.points(egui_plot::Points::new("표본", points).radius(4.0));
            });
    }
}
