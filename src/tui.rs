//! ratatui + crossterm front end for the lazydocker-rs app state.

use crate::app::{App, Panel, Tab};
use crate::docker::Runner;
use crossterm::event::{self, Event};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap};
use std::io::IsTerminal;

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    }
}

fn panel_items(app: &App, panel: Panel) -> Vec<ListItem<'static>> {
    match panel {
        Panel::Containers => app
            .visible_containers()
            .iter()
            .map(|c| {
                let mark = match c.state.as_str() {
                    "running" => "●",
                    "paused" => "‖",
                    _ => "○",
                };
                let color = if c.state == "running" {
                    Color::Green
                } else {
                    Color::DarkGray
                };
                ListItem::new(Line::styled(
                    format!("{} {}  {}", mark, c.name, c.status),
                    Style::default().fg(color),
                ))
            })
            .collect(),
        Panel::Services => app
            .services
            .iter()
            .map(|s| ListItem::new(format!("◆ {}  {}", s.name, s.project_name)))
            .collect(),
        Panel::Images => app
            .images
            .iter()
            .map(|i| ListItem::new(format!("▣ {}:{}  {}", i.repository, i.tag, i.size)))
            .collect(),
        Panel::Volumes => app
            .volumes
            .iter()
            .map(|v| ListItem::new(format!("▤ {}  {}", v.name, v.driver)))
            .collect(),
        Panel::Networks => app
            .networks
            .iter()
            .map(|n| ListItem::new(format!("▥ {}  {}", n.name, n.driver)))
            .collect(),
    }
}

fn details_lines(app: &App) -> Vec<String> {
    match app.panel {
        Panel::Containers => {
            if let Some(c) = app.selected_container() {
                if let Some((id, text)) = &app.inspect {
                    if id == &c.id {
                        return text.lines().map(|l| l.to_string()).collect();
                    }
                }
                vec![
                    format!("ID:      {}", c.id),
                    format!("Name:    {}", c.name),
                    format!("Image:   {}", c.image),
                    format!("State:   {}", c.state),
                    format!("Status:  {}", c.status),
                    format!("Ports:   {}", c.ports),
                    format!("Service: {}", c.service_name),
                    format!("Project: {}", c.project_name),
                    format!("Created: {}", c.created_at),
                ]
            } else {
                vec!["No container selected.".into()]
            }
        }
        Panel::Services => {
            if let Some(s) = app.selected_service() {
                vec![
                    format!("Name:    {}", s.name),
                    format!("ID:      {}", s.id),
                    format!("Project: {}", s.project_name),
                    format!(
                        "Container: {}",
                        s.container_id.clone().unwrap_or_else(|| "(none)".into())
                    ),
                ]
            } else {
                vec!["No service selected.".into()]
            }
        }
        Panel::Images => {
            if let Some(i) = app.selected_image() {
                vec![
                    format!("ID:         {}", i.id),
                    format!("Repository: {}", i.repository),
                    format!("Tag:        {}", i.tag),
                    format!("Digest:     {}", i.digest),
                    format!("Size:       {}", i.size),
                    format!("Created:    {}", i.created_at),
                ]
            } else {
                vec!["No image selected.".into()]
            }
        }
        Panel::Volumes => {
            if let Some(v) = app.selected_volume() {
                vec![
                    format!("Name:       {}", v.name),
                    format!("Driver:     {}", v.driver),
                    format!("Scope:      {}", v.scope),
                    format!("Mountpoint: {}", v.mountpoint),
                ]
            } else {
                vec!["No volume selected.".into()]
            }
        }
        Panel::Networks => {
            if let Some(n) = app.selected_network() {
                vec![
                    format!("ID:       {}", n.id),
                    format!("Name:     {}", n.name),
                    format!("Driver:   {}", n.driver),
                    format!("Scope:    {}", n.scope),
                    format!("Internal: {}", n.internal),
                ]
            } else {
                vec!["No network selected.".into()]
            }
        }
    }
}

pub fn draw(frame: &mut ratatui::Frame, app: &App) {
    let area = frame.area();
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(1)])
        .split(area);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(outer[0]);

    // Left: one block per panel.
    let mut constraints: Vec<Constraint> = Vec::new();
    for p in Panel::ALL {
        if p == Panel::Services && app.services.is_empty() {
            constraints.push(Constraint::Length(0));
        } else {
            constraints.push(Constraint::Ratio(1, 5));
        }
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(cols[0]);
    for (i, p) in Panel::ALL.iter().enumerate() {
        if rows[i].height == 0 {
            continue;
        }
        let focused = app.panel == *p;
        let items = panel_items(app, *p);
        let title = format!(" {} ({}) ", p.label(), items.len());
        let block = Block::bordered().title(title).border_style(if focused {
            Style::default().fg(Color::Green)
        } else {
            Style::default().fg(Color::DarkGray)
        });
        let sel = if focused {
            Some(app.sel[p.idx()])
        } else {
            None
        };
        let mut state = ListState::default().with_selected(sel);
        let list = List::new(items)
            .block(block)
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
            .highlight_symbol("> ");
        frame.render_stateful_widget(list, rows[i], &mut state);
    }

    // Right: tab bar + content.
    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(3)])
        .split(cols[1]);
    let mut tabs: Vec<String> = Vec::new();
    for t in [Tab::Details, Tab::Logs, Tab::Config] {
        if t == app.tab {
            tabs.push(format!("[{}]", t.label()));
        } else {
            tabs.push(format!(" {} ", t.label()));
        }
    }
    let tab_line = format!(" {}   {}", app.main_title(), tabs.join(" | "));
    frame.render_widget(Paragraph::new(tab_line), right[0]);

    let content: String = match app.tab {
        Tab::Details => details_lines(app).join("\n"),
        Tab::Logs => match &app.logs {
            Some((id, text)) if app.selected_container().map(|c| &c.id) == Some(id) => text.clone(),
            _ => "Press m (or Tab) to load the logs of the selected container.".to_string(),
        },
        Tab::Config => app.config_text.clone(),
    };
    let content_block = Block::bordered().title(format!(" {} ", app.main_title()));
    let paragraph = Paragraph::new(content)
        .block(content_block)
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, right[1]);

    // Bottom line: message or help.
    let bottom = match &app.message {
        Some(m) => format!(" {m}"),
        None => " q quit · ? help · tab view · ←→ panel · ↑↓ select · space menu · m logs · r restart · s stop · d remove · c custom commands · e hide stopped".to_string(),
    };
    frame.render_widget(Paragraph::new(bottom), outer[1]);

    // Overlays.
    if app.help {
        let help = "Keys\n\n ↑/k ↓/j  move      PgUp/PgDn  page      Home/End  first/last\n ←/h →/l  switch panel          tab  cycle view (Config, Logs, lazydocker config)\n space    action menu            m    view logs\n r restart  s stop  S start  p pause  u unpause  d remove\n c custom commands   e hide stopped (containers)   w open port\n U up / D down project (services)     ? help      q quit\n\nPress any key to close.";
        let area = centered(area, 88, 15);
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(help).block(Block::bordered().title(" Help ")),
            area,
        );
    }
    if let Some((prompt, _)) = &app.confirm {
        let area = centered(area, 56, 5);
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(format!("{prompt}\n\n[y]es / [n]o"))
                .block(Block::bordered().title(" Confirm ")),
            area,
        );
    }
    if let Some(menu) = &app.menu {
        let items: Vec<ListItem> = menu
            .items
            .iter()
            .map(|i| ListItem::new(i.label.clone()))
            .collect();
        let h = (menu.items.len() as u16 + 2).clamp(3, area.height);
        let area = centered(area, 56, h);
        frame.render_widget(Clear, area);
        let mut state = ListState::default().with_selected(Some(menu.index));
        let list = List::new(items)
            .block(Block::bordered().title(menu.title.clone()))
            .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
            .highlight_symbol("> ");
        frame.render_stateful_widget(list, area, &mut state);
    }
}

/// Run the TUI event loop until the user quits.
pub fn run(mut app: App, runner: &dyn Runner) -> Result<(), String> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("stdin is not a terminal".into());
    }
    let mut terminal = ratatui::init();
    let result = (|| -> Result<(), String> {
        loop {
            terminal
                .draw(|frame| draw(frame, &app))
                .map_err(|e| e.to_string())?;
            let ev = event::read().map_err(|e| e.to_string())?;
            if let Event::Key(key) = ev {
                if app.handle_key(key, runner) || app.quit {
                    break;
                }
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
