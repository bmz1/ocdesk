use super::empty_state;
use crate::{
    Workbench,
    inspector::Preview,
    ui::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, dot, pill, subtle_chip_btn},
};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const SECTION: TextStyle = TextStyle::new(10.5, 600.0).tracking(0.6);

pub(super) fn subagents_view(s: &Workbench, p: &Pal) -> El {
    let ins = &s.inspector;
    if ins.loading && ins.children.is_empty() && ins.jobs.is_empty() {
        return empty_state("agents-loading", "Loading subagents & tasks…", p);
    }
    if let Some(err) = ins.error {
        return empty_state("agents-error", err, p);
    }
    if ins.children.is_empty() && ins.jobs.is_empty() {
        return empty_state(
            "agents-empty",
            "No subagents or background jobs for this session.",
            p,
        );
    }

    let mut body = col()
        .key("subagents-body")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(10.0)
        .gap(12.0);

    if !ins.children.is_empty() {
        let mut group = col().key("subagent-sessions").w_full().gap(4.0).child(
            text("SUBAGENT SESSIONS")
                .font(SECTION)
                .color(p.faint)
                .px(6.0),
        );
        for child in &ins.children {
            let pid = child.project.clone();
            let cid = child.id.clone();
            let cdir = child.directory.clone();
            let dot_c = if child.running { p.warning } else { p.success };
            group = group.child(
                row()
                    .key(format!("child-{}", child.id))
                    .w_full()
                    .padding(10.0)
                    .radius(8.0)
                    .fill(p.layer1)
                    .border(0.5, p.border_muted)
                    .hover(p.hover)
                    .gap(8.0)
                    .center_y()
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.open_child_session(&pid, &cid, &cdir);
                    })
                    .child(dot(dot_c, 6.0))
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(child.title.clone())
                                    .font(BODY_SM_MED)
                                    .color(p.text)
                                    .truncate(),
                            )
                            .child(
                                text(if child.running { "Running" } else { "Idle" })
                                    .font(CAPTION)
                                    .color(p.faint),
                            ),
                    )
                    .child(text("Open ›").font(CAPTION).color(p.muted)),
            );
        }
        body = body.child(group);
    }

    if !ins.jobs.is_empty() {
        let mut group = col().key("background-jobs").w_full().gap(4.0).child(
            text("BACKGROUND TASKS")
                .font(SECTION)
                .color(p.faint)
                .px(6.0),
        );
        for job in &ins.jobs {
            let status_c = match job.status.as_str() {
                "running" => p.warning,
                "completed" => p.success,
                "error" => p.danger,
                _ => p.muted,
            };
            let open_child = job.child_session_id.clone();
            let mut card = row()
                .key(format!("job-{}", job.id))
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(0.5, p.border_muted)
                .gap(8.0)
                .center_y()
                .child(dot(status_c, 6.0))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(6.0)
                                .center_y()
                                .child(
                                    text(job.title.clone())
                                        .font(BODY_SM_MED)
                                        .color(p.text)
                                        .truncate()
                                        .shrink()
                                        .min_w(0.0),
                                )
                                .child(pill(job.kind.clone(), p.muted, p.bg_deep, p.border_muted)),
                        )
                        .child(
                            text(job.subtitle.clone())
                                .font(MONO_SM)
                                .color(p.faint)
                                .truncate(),
                        ),
                );
            if let Some(cid) = open_child {
                let project = s
                    .live
                    .as_ref()
                    .map(|l| l.project().to_owned())
                    .unwrap_or_default();
                let dir = s
                    .live
                    .as_ref()
                    .map(|l| l.directory().to_owned())
                    .unwrap_or_default();
                card = card
                    .hover(p.hover)
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.open_child_session(&project, &cid, &dir);
                    });
            }
            group = group.child(card);
        }
        body = body.child(group);
    }

    body
}

pub(super) fn artifacts_view(s: &Workbench, p: &Pal) -> El {
    let ins = &s.inspector;
    if ins.loading && ins.artifacts.is_empty() {
        return empty_state("artifacts-loading", "Loading artifacts…", p);
    }
    if let Some(err) = ins.error {
        return empty_state("artifacts-error", err, p);
    }
    if ins.artifacts.is_empty() {
        return empty_state(
            "artifacts-empty",
            "No artifacts attached to this session.",
            p,
        );
    }

    let mut list = col()
        .key("artifact-list")
        .w_full()
        .max_h(190.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.0)
        .gap(4.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted);
    for art in &ins.artifacts {
        let active = ins.selected_artifact.as_deref() == Some(art.id.as_str());
        let id = art.id.clone();
        list = list.child(
            row()
                .key(format!("art-{}", art.id))
                .w_full()
                .padding(8.0)
                .radius(7.0)
                .gap(8.0)
                .center_y()
                .fill(if active {
                    p.row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.open_inspector_artifact(id.clone(), None);
                })
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(art.title.clone())
                                .font(BODY_SM_MED)
                                .color(if active { p.text } else { p.muted })
                                .truncate(),
                        )
                        .child(
                            text(art.entry.clone())
                                .font(MONO_SM)
                                .color(p.faint)
                                .truncate(),
                        ),
                )
                .child(pill(
                    art.provider.clone(),
                    p.muted,
                    p.layer1,
                    p.border_muted,
                )),
        );
    }

    let preview_el = if let Some(prev) = &ins.artifact_preview {
        let art_id = ins.selected_artifact.clone().unwrap_or_default();
        preview_pane(prev, Some(art_id), p)
    } else {
        empty_state("artifact-select", "Select an artifact to preview.", p)
    };

    col()
        .key("artifacts-body")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(list)
        .child(preview_el)
}

pub(super) fn files_view(s: &Workbench, p: &Pal) -> El {
    let ins = &s.inspector;
    let parent_path = ins
        .current_path
        .rsplit_once('/')
        .map(|(head, _)| head.to_owned())
        .unwrap_or_default();
    let has_parent = !ins.current_path.is_empty();
    let base_dir = s.live.as_ref().map(|l| l.directory()).unwrap_or_default();
    let open_target = if ins.current_path.is_empty() {
        base_dir.to_owned()
    } else {
        format!("{}/{}", base_dir.trim_end_matches('/'), ins.current_path)
    };

    let controls = col()
        .key("files-controls")
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .children(has_parent.then(|| {
                    subtle_chip_btn("files-up", "↑".into(), false, p).on_press(
                        move |s: &mut Workbench, _: &mut Tx| {
                            s.browse_inspector_dir(parent_path.clone());
                        },
                    )
                }))
                .child(
                    text(if ins.current_path.is_empty() {
                        "/"
                    } else {
                        &ins.current_path
                    })
                    .font(MONO_SM)
                    .color(p.muted)
                    .truncate()
                    .shrink()
                    .min_w(0.0),
                )
                .child(spacer())
                .child(
                    subtle_chip_btn("files-open", "Open".into(), false, p).on_press(
                        move |_: &mut Workbench, tx: &mut Tx| {
                            let _ = tx.open_path(&open_target);
                        },
                    ),
                ),
        )
        .child(
            row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .gap(6.0)
                .radius(7.0)
                .fill(p.search_bg)
                .border(0.5, p.border_muted)
                .center_y()
                .on_press(|s: &mut Workbench, tx: &mut Tx| {
                    s.inspector.file_filter.focused = true;
                    tx.focus("inspector-file-search", false);
                })
                .child(
                    if ins.file_filter.text.is_empty() && !ins.file_filter.focused {
                        text("Filter files…").font(BODY_SM).color(p.faint)
                    } else {
                        rune::text_input(&ins.file_filter, BODY_SM)
                            .key("inspector-file-search")
                            .w_full()
                            .on_edit(|s: &mut Workbench| &mut s.inspector.file_filter)
                            .on_submit(|s: &mut Workbench, _: &mut Tx| {
                                s.refresh_inspector();
                            })
                    },
                ),
        );

    let list_body = if ins.loading && ins.files.is_empty() {
        empty_state("files-loading", "Loading files…", p)
    } else if let Some(err) = ins.error {
        empty_state("files-error", err, p)
    } else if ins.files.is_empty() {
        empty_state("files-empty", "Directory is empty.", p)
    } else {
        let mut list = col()
            .key("file-list")
            .w_full()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(6.0)
            .gap(1.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted);
        list = if ins.file_preview.is_some() {
            list.max_h(190.0)
        } else {
            list.grow(1.0).shrink().min_h(0.0)
        };
        for entry in &ins.files {
            let path = entry.path.clone();
            let is_dir = entry.is_dir;
            let selected = ins
                .file_preview
                .as_ref()
                .is_some_and(|fp| fp.title == entry.path);
            list = list.child(
                row()
                    .key(format!("fs-{}", entry.path))
                    .w_full()
                    .h(25.0)
                    .px(8.0)
                    .radius(6.0)
                    .gap(6.0)
                    .center_y()
                    .fill(if selected {
                        p.row_active
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(p.hover)
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        if is_dir {
                            s.browse_inspector_dir(path.clone());
                        } else {
                            s.open_inspector_file(path.clone());
                        }
                    })
                    .child(
                        text(if is_dir { "▸" } else { "·" })
                            .font(MONO_SM)
                            .color(if is_dir { p.accent } else { p.faint }),
                    )
                    .child(
                        text(if is_dir {
                            format!("{}/", entry.name)
                        } else {
                            entry.name.clone()
                        })
                        .font(MONO_SM)
                        .color(if selected || is_dir { p.text } else { p.muted })
                        .truncate(),
                    ),
            );
        }
        list
    };

    col()
        .key("files-body")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(controls)
        .child(list_body)
        .children(
            ins.file_preview
                .as_ref()
                .map(|prev| preview_pane(prev, None, p)),
        )
}

fn preview_pane(prev: &Preview, artifact_id: Option<String>, p: &Pal) -> El {
    let header = row()
        .key("preview-header")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(
            text(prev.title.clone())
                .font(BODY_SM_MED)
                .color(p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        );
    let file_tab_bar = artifact_id
        .filter(|_| prev.file_tabs.len() > 1)
        .map(|art_id| {
            let mut bar = row()
                .key("preview-file-tabs")
                .w_full()
                .px(10.0)
                .py(5.0)
                .gap(4.0)
                .flex_wrap()
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted);
            for f in prev.file_tabs.iter().take(6) {
                let aid = art_id.clone();
                let file = f.clone();
                let active = prev.active_file == *f;
                bar = bar.child(
                    subtle_chip_btn(format!("art-file-{f}"), f.clone(), active, p).on_press(
                        move |s: &mut Workbench, _: &mut Tx| {
                            s.open_inspector_artifact(aid.clone(), Some(file.clone()));
                        },
                    ),
                );
            }
            bar
        });

    if let Some(err) = prev.error {
        return col()
            .key("preview-err-wrap")
            .w_full()
            .grow(1.0)
            .child(header)
            .children(file_tab_bar)
            .child(empty_state("preview-err", err, p));
    }

    let mut lines = col()
        .key("preview-lines")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .py(6.0);
    for (i, line) in prev.lines.iter().enumerate() {
        lines = lines.child(
            row()
                .key(format!("pv-ln-{i}"))
                .w_full()
                .px(10.0)
                .py(0.5)
                .gap(8.0)
                .child(text(format!("{:>3}", i + 1)).font(MONO_SM).color(p.faint))
                .child(text(line.clone()).font(MONO_SM).color(p.text)),
        );
    }
    if prev.truncated {
        lines = lines.child(
            text("Preview truncated (64 KiB / 600 lines max)")
                .key("preview-truncated")
                .font(CAPTION)
                .color(p.warning)
                .px(10.0)
                .py(6.0),
        );
    }

    col()
        .key("preview-pane")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(header)
        .children(file_tab_bar)
        .child(lines)
}
