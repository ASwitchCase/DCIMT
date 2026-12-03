/* Integration Tracker UI. Plain JavaScript, no build step. */
'use strict';

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);

const state = {
  meta: null,
  view: 'dashboard',
  packages: [],
  employees: [],
  filters: { q: '', stage: '', severity: '', person: '', hideDone: false },
  sort: { key: 'name', dir: 1 },
  importPreview: null,
};

// ---------- helpers ----------
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const stageColor = (stage) => `var(--s${state.meta.stages.indexOf(stage) + 1})`;
const isDone = (p) => p.stage === state.meta.done_stage;
const fmtDate = (ts) => (ts || '').slice(0, 10);
const today = () => new Date().toISOString().slice(0, 10);

function toast(msg, isError = false) {
  const el = document.createElement('div');
  el.className = 'toast' + (isError ? ' error' : '');
  el.textContent = msg;
  $('#toasts').appendChild(el);
  setTimeout(() => el.remove(), isError ? 7000 : 3500);
}

async function run(fn) {
  try {
    return await fn();
  } catch (err) {
    console.error(err);
    toast(typeof err === 'string' ? err : (err && err.message) || 'Something went wrong', true);
  }
}

async function confirmBox(message, title = 'Please confirm') {
  return T.dialog.ask(message, { title, kind: 'warning' });
}

function sevPill(sev) {
  if (!sev) return '<span class="muted">–</span>';
  return `<span class="pill sev-${esc(sev)}"><i></i>${esc(sev)}</span>`;
}

function stageSelect(stage, cls = '') {
  return `<select class="${cls}">${state.meta.stages
    .map((s) => `<option ${s === stage ? 'selected' : ''}>${esc(s)}</option>`)
    .join('')}</select>`;
}

// tooltip
const tip = $('#tip');
function showTip(html, ev) {
  tip.innerHTML = html;
  tip.style.opacity = 1;
  const x = Math.min(ev.clientX + 14, window.innerWidth - tip.offsetWidth - 8);
  const y = Math.min(ev.clientY + 14, window.innerHeight - tip.offsetHeight - 8);
  tip.style.left = x + 'px';
  tip.style.top = y + 'px';
}
const hideTip = () => (tip.style.opacity = 0);
document.addEventListener('mousemove', (ev) => {
  const t = ev.target.closest('[data-tip]');
  if (t) showTip(t.dataset.tip, ev);
  else hideTip();
});

// ---------- data ----------
async function loadAll() {
  [state.packages, state.employees] = await Promise.all([invoke('list_packages'), invoke('list_employees')]);
}

// ---------- navigation ----------
function go(view) {
  state.view = view;
  $$('nav.side a').forEach((a) => a.classList.toggle('active', a.dataset.view === view));
  closeDrawer();
  render();
}
$$('nav.side a').forEach((a) => a.addEventListener('click', () => go(a.dataset.view)));

async function render() {
  const main = $('#main');
  main.scrollTop = 0;
  if (state.view === 'dashboard') return renderDashboard(main);
  if (state.view === 'packages') return renderPackages(main);
  if (state.view === 'people') return renderPeople(main);
  if (state.view === 'io') return renderIO(main);
  if (state.view === 'settings') return renderSettings(main);
}

// ---------- dashboard ----------
async function renderDashboard(main) {
  const a = await invoke('analytics');
  const pct = a.total ? Math.round((a.done / a.total) * 100) : 0;
  const stages = state.meta.stages;

  const maxStage = Math.max(1, ...a.by_stage.map((x) => x.count));
  const stageBars = a.by_stage
    .map(
      (x) => `<div class="row-hit" data-stage="${esc(x.label)}" data-tip="${esc(x.label)}: <b>${x.count}</b> package${x.count === 1 ? '' : 's'}<br>Click to see them">
        <div class="lbl"><span class="dot" style="background:${stageColor(x.label)}"></span>${esc(x.label)}</div>
        <div class="track"><div class="fill" style="width:${(x.count / maxStage) * 100}%;background:${stageColor(x.label)}"></div></div>
        <div class="num">${x.count}</div></div>`
    )
    .join('');

  const maxSev = Math.max(1, ...a.open_by_severity.map((x) => x.count));
  const sevVar = { High: '--sev-high', Medium: '--sev-med', Low: '--sev-low', None: '--sev-none', 'Not set': '--unset' };
  const sevBars = a.open_by_severity
    .map(
      (x) => `<div class="row-hit" data-sev="${esc(x.label)}" data-tip="${esc(x.label)} severity, still open: <b>${x.count}</b>">
        <div class="lbl">${esc(x.label)}</div>
        <div class="track"><div class="fill" style="width:${(x.count / maxSev) * 100}%;background:var(${sevVar[x.label]})"></div></div>
        <div class="num">${x.count}</div></div>`
    )
    .join('');

  const maxLoad = Math.max(1, ...a.by_employee.map((x) => x.total));
  const legend = `<div class="legend">${stages.map((s) => `<span><i style="background:${stageColor(s)}"></i>${esc(s)}</span>`).join('')}</div>`;
  const loadBars = a.by_employee.length
    ? legend +
      `<div class="hbars">${a.by_employee
        .map((e) => {
          const segs = e.by_stage
            .map((n, i) =>
              n
                ? `<span style="width:${(n / maxLoad) * 100}%;background:var(--s${i + 1})" data-tip="${esc(e.name)}<br>${esc(stages[i])}: <b>${n}</b>"></span>`
                : ''
            )
            .join('');
          const open = e.total - e.by_stage[stages.indexOf(state.meta.done_stage)];
          return `<div class="row-hit" data-person="${e.id}"><div class="lbl">${esc(e.name)}</div><div class="track"><div class="stack">${segs}</div></div><div class="num">${open} open / ${e.total}</div></div>`;
        })
        .join('')}</div>`
    : `<div class="empty">No one is assigned to a package yet. Add people on the People page, then assign them to packages.</div>`;

  const attention = a.attention.length
    ? `<div class="table-wrap"><table><thead><tr><th>Package</th><th>Stage</th><th>Severity</th><th>Assigned</th><th>Notes</th></tr></thead><tbody>${a.attention
        .map(
          (p) => `<tr data-id="${p.id}"><td class="name">${esc(p.name)}</td><td><span class="dot" style="background:${stageColor(p.stage)}"></span>${esc(p.stage)}</td><td>${sevPill(p.severity)}</td>
          <td>${p.assignees.length ? p.assignees.map((x) => `<span class="chip">${esc(x.name)}</span>`).join('') : '<span class="muted">Nobody</span>'}</td><td class="notes"><div>${esc(p.notes)}</div></td></tr>`
        )
        .join('')}</tbody></table></div>`
    : `<div class="card empty">Nothing is blocked or high severity right now.</div>`;

  main.innerHTML = `
    <div class="page-head"><h1>Dashboard</h1><span class="sub">${a.total} packages</span><span class="spacer"></span>
      <button class="btn" id="dash-pdf">Download PDF report</button></div>
    <div class="kpis">
      <div class="card kpi"><div class="label">Done (no issues)</div><div class="value">${pct}%</div><div class="label">${a.done} of ${a.total} packages</div><div class="meter"><div style="width:${pct}%"></div></div></div>
      <div class="card kpi link" data-goto="open"><div class="label">Still open</div><div class="value">${a.open}</div></div>
      <div class="card kpi link" data-goto="Blocked"><div class="label">Blocked</div><div class="value">${a.blocked}</div></div>
      <div class="card kpi link" data-goto="High"><div class="label">High severity, open</div><div class="value">${a.high_open}</div></div>
      <div class="card kpi link" data-goto="unassigned"><div class="label">Open, nobody assigned</div><div class="value">${a.unassigned_open}</div></div>
      <div class="card kpi"><div class="label">Stage changes, last 7 days</div><div class="value">${a.changed_last_7_days}</div></div>
    </div>
    <div class="grid2">
      <div class="card"><h2>Packages by stage</h2><p class="hint">Click a stage to list its packages.</p><div class="hbars">${stageBars}</div></div>
      <div class="card"><h2>Progress over time</h2><p class="hint">Packages at "${esc(state.meta.done_stage)}", from the stage history.</p><div class="linechart" id="line"></div></div>
    </div>
    <div class="grid2">
      <div class="card"><h2>Workload by person</h2><p class="hint">Assigned packages, split by stage.</p>${loadBars}</div>
      <div class="card"><h2>Open packages by severity</h2><p class="hint">Packages not yet at "${esc(state.meta.done_stage)}".</p><div class="hbars">${sevBars}</div></div>
    </div>
    <div class="page-head" style="margin-top:8px"><h1 style="font-size:17px">Needs attention</h1><span class="sub">Blocked or high severity, not done</span></div>
    ${attention}`;

  drawLine($('#line'), a.timeline);

  $$('[data-stage]', main).forEach((el) => el.addEventListener('click', () => showPackages({ stage: el.dataset.stage })));
  $$('[data-sev]', main).forEach((el) => el.addEventListener('click', () => showPackages({ severity: el.dataset.sev === 'Not set' ? '__none' : el.dataset.sev, hideDone: true })));
  $$('[data-person]', main).forEach((el) => el.addEventListener('click', () => showPackages({ person: el.dataset.person })));
  $$('[data-goto]', main).forEach((el) =>
    el.addEventListener('click', () => {
      const g = el.dataset.goto;
      if (g === 'open') showPackages({ hideDone: true });
      else if (g === 'Blocked') showPackages({ stage: 'Blocked' });
      else if (g === 'High') showPackages({ severity: 'High', hideDone: true });
      else if (g === 'unassigned') showPackages({ person: '__none', hideDone: true });
    })
  );
  $$('tr[data-id]', main).forEach((tr) => tr.addEventListener('click', () => openPackage(+tr.dataset.id)));
  $('#dash-pdf').addEventListener('click', () => run(exportPdf));
}

function drawLine(el, pts) {
  if (!pts.length) {
    el.innerHTML = '<div class="empty">No history yet.</div>';
    return;
  }
  const W = 560, H = 200, L = 34, R = 12, Tp = 10, B = 26;
  const maxY = Math.max(1, ...pts.map((p) => p.total));
  const t0 = new Date(pts[0].date).getTime();
  const t1 = Math.max(t0 + 86400000, new Date(pts[pts.length - 1].date).getTime());
  const x = (d) => L + ((new Date(d).getTime() - t0) / (t1 - t0)) * (W - L - R);
  const y = (v) => Tp + (1 - v / maxY) * (H - Tp - B);
  // step line: value holds until the next change
  let d = '';
  pts.forEach((p, i) => {
    d += i === 0 ? `M${x(p.date)},${y(p.done)}` : `H${x(p.date)}V${y(p.done)}`;
  });
  const ticks = [0, Math.round(maxY / 2), maxY];
  const grid = ticks
    .map((t) => `<line class="gridline" x1="${L}" x2="${W - R}" y1="${y(t)}" y2="${y(t)}"/><text x="${L - 6}" y="${y(t) + 4}" text-anchor="end">${t}</text>`)
    .join('');
  const xl = [pts[0].date, pts[pts.length - 1].date];
  const dots = pts
    .map(
      (p) => `<circle cx="${x(p.date)}" cy="${y(p.done)}" r="4" fill="var(--s7)" stroke="var(--surface)" stroke-width="2"/>
      <rect x="${x(p.date) - 12}" y="${Tp}" width="24" height="${H - Tp - B}" fill="transparent" data-tip="${p.date}<br>Done: <b>${p.done}</b> of ${p.total}"/>`
    )
    .join('');
  el.innerHTML = `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="Packages done over time">
    <g class="axis">${grid}<text x="${L}" y="${H - 6}">${xl[0]}</text><text x="${W - R}" y="${H - 6}" text-anchor="end">${xl[1]}</text></g>
    <path d="${d}" fill="none" stroke="var(--s7)" stroke-width="2" vector-effect="non-scaling-stroke"/>${dots}</svg>`;
}

function showPackages(filters) {
  state.filters = { q: '', stage: '', severity: '', person: '', hideDone: false, ...filters };
  go('packages');
}

// ---------- packages ----------
function filteredPackages() {
  const f = state.filters;
  const q = f.q.trim().toLowerCase();
  let rows = state.packages.filter((p) => {
    if (f.stage && p.stage !== f.stage) return false;
    if (f.severity === '__none' ? p.severity !== '' : f.severity && p.severity !== f.severity) return false;
    if (f.person === '__none' ? p.assignees.length : f.person && !p.assignees.some((a) => String(a.id) === String(f.person))) return false;
    if (f.hideDone && isDone(p)) return false;
    if (q) {
      const hay = [p.name, p.notes, p.pipeline_name, p.pipeline_version, ...p.assignees.map((a) => a.name)].join(' ').toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });
  const { key, dir } = state.sort;
  const sevRank = { High: 0, Medium: 1, Low: 2, None: 3, '': 4 };
  const val = (p) =>
    key === 'stage' ? state.meta.stages.indexOf(p.stage)
    : key === 'severity' ? sevRank[p.severity]
    : key === 'assignees' ? p.assignees.map((a) => a.name).join(', ').toLowerCase() || '￿'
    : String(p[key] ?? '').toLowerCase();
  rows.sort((a, b) => {
    const va = val(a), vb = val(b);
    return (va < vb ? -1 : va > vb ? 1 : a.name.localeCompare(b.name)) * dir;
  });
  return rows;
}

function renderPackages(main) {
  const f = state.filters;
  const opt = (v, label, cur) => `<option value="${esc(v)}" ${String(cur) === String(v) ? 'selected' : ''}>${esc(label)}</option>`;
  main.innerHTML = `
    <div class="page-head"><h1>Packages</h1><span class="spacer"></span><button class="btn primary" id="new-pkg">+ New package</button></div>
    <div class="toolbar">
      <input type="search" id="f-q" placeholder="Search name, notes, pipeline, person" value="${esc(f.q)}">
      <select id="f-stage">${opt('', 'All stages', f.stage)}${state.meta.stages.map((s) => opt(s, s, f.stage)).join('')}</select>
      <select id="f-sev">${opt('', 'Any severity', f.severity)}${state.meta.severities.map((s) => opt(s, s, f.severity)).join('')}${opt('__none', 'Not set', f.severity)}</select>
      <select id="f-person">${opt('', 'Anyone', f.person)}${opt('__none', 'Nobody assigned', f.person)}${state.employees.map((e) => opt(e.id, e.name, f.person)).join('')}</select>
      <label style="display:flex;gap:6px;align-items:center"><input type="checkbox" id="f-done" ${f.hideDone ? 'checked' : ''}> Hide done</label>
      <button class="btn" id="f-clear">Clear filters</button>
      <span class="count" id="count"></span>
    </div>
    <div class="table-wrap"><table>
      <thead><tr>${[
        ['name', 'Package'], ['stage', 'Stage'], ['severity', 'Severity'], ['assignees', 'Assigned'], ['notes', 'Notes'], ['pipeline_version', 'Pipeline'], ['updated_at', 'Updated'],
      ].map(([k, l]) => `<th class="sortable" data-key="${k}">${l}<span class="arrow">${state.sort.key === k ? (state.sort.dir > 0 ? '▲' : '▼') : ''}</span></th>`).join('')}</tr></thead>
      <tbody id="pkg-body"></tbody></table></div>`;

  const body = $('#pkg-body');
  const paint = () => {
    const rows = filteredPackages();
    $('#count').textContent = `${rows.length} of ${state.packages.length}`;
    body.innerHTML = rows.length
      ? rows
          .map(
            (p) => `<tr data-id="${p.id}">
        <td class="name">${esc(p.name)}</td>
        <td class="stage-cell"><span class="dot" style="background:${stageColor(p.stage)}"></span>${stageSelect(p.stage, 'stage-select')}</td>
        <td>${sevPill(p.severity)}</td>
        <td>${p.assignees.map((a) => `<span class="chip">${esc(a.name)}</span>`).join('') || '<span class="muted">–</span>'}</td>
        <td class="notes"><div>${esc(p.notes)}</div></td>
        <td class="muted">${esc(p.pipeline_version)}</td>
        <td class="muted">${fmtDate(p.updated_at)}</td></tr>`
          )
          .join('')
      : `<tr><td colspan="7" class="empty">${state.packages.length ? 'No packages match these filters.' : 'No packages yet. Import your spreadsheet on the Import &amp; reports page, or add one with + New package.'}</td></tr>`;
  };
  paint();

  body.addEventListener('click', (ev) => {
    if (ev.target.closest('select')) return;
    const tr = ev.target.closest('tr[data-id]');
    if (tr) openPackage(+tr.dataset.id);
  });
  body.addEventListener('change', (ev) => {
    const sel = ev.target.closest('select.stage-select');
    if (!sel) return;
    const id = +sel.closest('tr').dataset.id;
    run(async () => {
      const updated = await invoke('set_stage', { id, stage: sel.value });
      Object.assign(state.packages.find((p) => p.id === id), updated);
      sel.previousElementSibling.style.background = stageColor(updated.stage);
      toast(`${updated.name}: ${updated.stage}`);
    });
  });
  $('#f-q').addEventListener('input', (e) => { f.q = e.target.value; paint(); });
  $('#f-stage').addEventListener('change', (e) => { f.stage = e.target.value; paint(); });
  $('#f-sev').addEventListener('change', (e) => { f.severity = e.target.value; paint(); });
  $('#f-person').addEventListener('change', (e) => { f.person = e.target.value; paint(); });
  $('#f-done').addEventListener('change', (e) => { f.hideDone = e.target.checked; paint(); });
  $('#f-clear').addEventListener('click', () => { state.filters = { q: '', stage: '', severity: '', person: '', hideDone: false }; renderPackages(main); });
  $$('th.sortable', main).forEach((th) =>
    th.addEventListener('click', () => {
      const k = th.dataset.key;
      state.sort = { key: k, dir: state.sort.key === k ? -state.sort.dir : 1 };
      renderPackages(main);
    })
  );
  $('#new-pkg').addEventListener('click', () => openPackage(null));
  $('#f-q').focus();
}

// ---------- drawer ----------
const drawer = $('#drawer');
const scrim = $('#scrim');
function openDrawer(html) {
  drawer.innerHTML = html;
  drawer.classList.add('open');
  scrim.classList.add('open');
  drawer.setAttribute('aria-hidden', 'false');
}
function closeDrawer() {
  drawer.classList.remove('open');
  scrim.classList.remove('open');
  drawer.setAttribute('aria-hidden', 'true');
}
scrim.addEventListener('click', closeDrawer);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeDrawer(); });

async function openPackage(id) {
  const blank = { id: null, name: '', stage: state.meta.stages[0], severity: '', notes: '', ellucian_version: '', pipeline_version: '', pipeline_name: '', sharepoint_subpipeline: '', sp_version: '', sftp_auth: '', assignees: [] };
  const p = id == null ? blank : state.packages.find((x) => x.id === id);
  const history = id == null ? [] : await invoke('package_history', { id });
  const assigned = new Set(p.assignees.map((a) => a.id));
  const sel = (name, values, cur, emptyLabel) =>
    `<select name="${name}">${emptyLabel !== undefined ? `<option value="">${esc(emptyLabel)}</option>` : ''}${values.map((v) => `<option ${v === cur ? 'selected' : ''}>${esc(v)}</option>`).join('')}</select>`;
  const people = state.employees.filter((e) => e.active || assigned.has(e.id));

  openDrawer(`
    <header><h2>${id == null ? 'New package' : esc(p.name)}</h2><button class="btn" data-close>✕</button></header>
    <div class="body"><form class="form" id="pkg-form" autocomplete="off">
      <label class="full">Package name<input type="text" name="name" value="${esc(p.name)}" required></label>
      <label>Stage${sel('stage', state.meta.stages, p.stage)}</label>
      <label>Severity${sel('severity', state.meta.severities, p.severity, 'Not set')}</label>
      <label class="full">Notes / current issue<textarea name="notes">${esc(p.notes)}</textarea></label>
      <div class="full"><div class="section-title" style="margin-top:4px">Assigned to</div>
        ${people.length ? `<div class="picker">${people.map((e) => `<label><input type="checkbox" name="assignee" value="${e.id}" ${assigned.has(e.id) ? 'checked' : ''}>${esc(e.name)}<span class="meta">${e.open_count} open</span></label>`).join('')}</div>`
          : '<div class="hint" style="color:var(--text-2);font-size:13px">No people yet. Add them on the People page.</div>'}
      </div>
      <div class="full section-title">Pipeline details</div>
      <label>Ellucian version<input type="text" name="ellucian_version" value="${esc(p.ellucian_version)}"></label>
      <label>SHU pipeline version<input type="text" name="pipeline_version" value="${esc(p.pipeline_version)}"></label>
      <label class="full">Pipeline name<input type="text" name="pipeline_name" value="${esc(p.pipeline_name)}"></label>
      <label class="full">SharePoint sub-pipeline<input type="text" name="sharepoint_subpipeline" value="${esc(p.sharepoint_subpipeline)}"></label>
      <label>SP version<input type="text" name="sp_version" value="${esc(p.sp_version)}"></label>
      <label>SFTP auth${sel('sftp_auth', state.meta.sftp_auth, p.sftp_auth, 'None')}</label>
    </form>
    ${history.length ? `<div class="section-title">Stage history</div><ul class="history">${history.map((h) => `<li><time>${esc(h.changed_at.slice(0, 16))}</time><span>${h.from_stage ? `${esc(h.from_stage)} → ` : ''}<b>${esc(h.to_stage)}</b> <span style="color:var(--text-2)">(${esc(h.source)})</span></span></li>`).join('')}</ul>` : ''}
    </div>
    <footer>${id != null ? '<button class="btn danger" id="del">Delete</button>' : ''}<span class="spacer"></span><button class="btn" data-close>Cancel</button><button class="btn primary" id="save">Save</button></footer>`);

  $$('[data-close]', drawer).forEach((b) => b.addEventListener('click', closeDrawer));
  $('[name=name]', drawer).focus();
  const save = () =>
    run(async () => {
      const fd = new FormData($('#pkg-form'));
      const input = {
        id: p.id,
        name: fd.get('name'), stage: fd.get('stage'), severity: fd.get('severity'), notes: fd.get('notes'),
        ellucian_version: fd.get('ellucian_version'), pipeline_version: fd.get('pipeline_version'), pipeline_name: fd.get('pipeline_name'),
        sharepoint_subpipeline: fd.get('sharepoint_subpipeline'), sp_version: fd.get('sp_version'), sftp_auth: fd.get('sftp_auth'),
        assignee_ids: fd.getAll('assignee').map(Number),
      };
      const saved = await invoke('save_package', { input });
      await loadAll();
      closeDrawer();
      toast(`Saved ${saved.name}`);
      render();
    });
  $('#save', drawer).addEventListener('click', save);
  $('#pkg-form').addEventListener('submit', (e) => { e.preventDefault(); save(); });
  const del = $('#del', drawer);
  if (del)
    del.addEventListener('click', () =>
      run(async () => {
        if (!(await confirmBox(`Delete "${p.name}"? This also removes its history and assignments.`, 'Delete package'))) return;
        await invoke('delete_package', { id: p.id });
        await loadAll();
        closeDrawer();
        toast(`Deleted ${p.name}`);
        render();
      })
    );
}

// ---------- people ----------
function renderPeople(main) {
  main.innerHTML = `
    <div class="page-head"><h1>People</h1><span class="sub">${state.employees.length} people</span><span class="spacer"></span><button class="btn primary" id="new-emp">+ Add person</button></div>
    <div class="table-wrap"><table><thead><tr><th>Name</th><th>Role</th><th>Email</th><th>Open packages</th><th>Total assigned</th><th>Status</th></tr></thead>
    <tbody>${state.employees.length ? state.employees
      .map((e) => `<tr data-id="${e.id}"><td class="name">${esc(e.name)}</td><td>${esc(e.role)}</td><td class="muted">${esc(e.email)}</td><td>${e.open_count}</td><td class="muted">${e.package_count}</td><td>${e.active ? 'Active' : '<span class="muted">Inactive</span>'}</td></tr>`)
      .join('') : '<tr><td colspan="6" class="empty">No people yet. Add your team, then assign them to packages.</td></tr>'}</tbody></table></div>`;
  $$('tr[data-id]', main).forEach((tr) => tr.addEventListener('click', () => openEmployee(+tr.dataset.id)));
  $('#new-emp').addEventListener('click', () => openEmployee(null));
}

async function openEmployee(id) {
  const e = id == null ? { id: null, name: '', email: '', role: '', active: true } : state.employees.find((x) => x.id === id);
  const mine = new Set(id == null ? [] : await invoke('employee_package_ids', { id }));
  const pkgs = [...state.packages].sort((a, b) => (mine.has(b.id) - mine.has(a.id)) || a.name.localeCompare(b.name));
  openDrawer(`
    <header><h2>${id == null ? 'Add person' : esc(e.name)}</h2><button class="btn" data-close>✕</button></header>
    <div class="body"><form class="form" id="emp-form" autocomplete="off">
      <label class="full">Name<input type="text" name="name" value="${esc(e.name)}" required></label>
      <label>Role<input type="text" name="role" value="${esc(e.role)}" placeholder="e.g. Developer"></label>
      <label>Email<input type="email" name="email" value="${esc(e.email)}"></label>
      <label class="full" style="flex-direction:row;align-items:center;gap:8px;font-weight:400;color:var(--text)"><input type="checkbox" name="active" ${e.active ? 'checked' : ''}> Active (shows up when assigning packages)</label>
      <div class="full"><div class="section-title">Assigned packages <span id="emp-count" style="text-transform:none;letter-spacing:0"></span></div>
        <input type="search" id="emp-pkg-q" placeholder="Filter packages" style="width:100%;margin-bottom:8px">
        <div class="picker" style="max-height:340px">${pkgs.map((p) => `<label data-name="${esc(p.name.toLowerCase())}"><input type="checkbox" name="pkg" value="${p.id}" ${mine.has(p.id) ? 'checked' : ''}>${esc(p.name)}<span class="meta"><span class="dot" style="background:${stageColor(p.stage)}"></span>${esc(p.stage)}</span></label>`).join('')}</div>
      </div>
    </form></div>
    <footer>${id != null ? '<button class="btn danger" id="del">Delete</button>' : ''}<span class="spacer"></span><button class="btn" data-close>Cancel</button><button class="btn primary" id="save">Save</button></footer>`);
  $$('[data-close]', drawer).forEach((b) => b.addEventListener('click', closeDrawer));
  $('[name=name]', drawer).focus();
  const count = () => ($('#emp-count').textContent = `(${$$('[name=pkg]:checked', drawer).length})`);
  count();
  drawer.addEventListener('change', count);
  $('#emp-pkg-q').addEventListener('input', (ev) => {
    const q = ev.target.value.toLowerCase();
    $$('.picker label', drawer).forEach((l) => (l.style.display = l.dataset.name.includes(q) ? '' : 'none'));
  });
  const save = () =>
    run(async () => {
      const fd = new FormData($('#emp-form'));
      const saved = await invoke('save_employee', { input: { id: e.id, name: fd.get('name'), role: fd.get('role'), email: fd.get('email'), active: fd.get('active') === 'on' } });
      await invoke('set_employee_packages', { id: saved.id, packageIds: fd.getAll('pkg').map(Number) });
      await loadAll();
      closeDrawer();
      toast(`Saved ${saved.name}`);
      render();
    });
  $('#save', drawer).addEventListener('click', save);
  $('#emp-form').addEventListener('submit', (ev) => { ev.preventDefault(); save(); });
  const del = $('#del', drawer);
  if (del)
    del.addEventListener('click', () =>
      run(async () => {
        if (!(await confirmBox(`Remove ${e.name}? Their packages stay, but will no longer be assigned to them.`, 'Remove person'))) return;
        await invoke('delete_employee', { id: e.id });
        await loadAll();
        closeDrawer();
        render();
      })
    );
}

// ---------- import / export ----------
const CSV_FILTER = [{ name: 'CSV file', extensions: ['csv'] }];

async function pickSave(defaultName, filters) {
  return T.dialog.save({ defaultPath: defaultName, filters });
}

function renderIO(main) {
  main.innerHTML = `
    <div class="page-head"><h1>Import &amp; reports</h1></div>
    <div class="io-grid">
      <div class="card"><h2>Import from CSV</h2><p class="hint">Works with the original spreadsheet (saved as CSV) and with this app's own CSV export. You'll see a preview before anything changes. Packages are matched by name: new names are added, existing ones are updated.</p>
        <div class="actions"><button class="btn primary" id="imp">Choose CSV file…</button></div></div>
      <div class="card"><h2>Export data (CSV)</h2><p class="hint">Every package with all of its fields and assignments. Opens in Excel, and can be imported back in.</p>
        <div class="actions"><button class="btn" id="exp">Export CSV…</button></div></div>
      <div class="card"><h2>Status report</h2><p class="hint">A clean summary for sharing: progress, stage counts, workload by person, and every package grouped by stage.</p>
        <div class="actions"><button class="btn primary" id="rep-pdf">PDF report…</button><button class="btn" id="rep-csv">CSV report…</button></div></div>
    </div>
    <div id="preview"></div>`;
  $('#imp').addEventListener('click', () => run(startImport));
  $('#exp').addEventListener('click', () =>
    run(async () => {
      const path = await pickSave(`integration-packages-${today()}.csv`, CSV_FILTER);
      if (!path) return;
      await invoke('export_csv', { path });
      toast('Exported CSV');
    })
  );
  $('#rep-csv').addEventListener('click', () =>
    run(async () => {
      const path = await pickSave(`integration-report-${today()}.csv`, CSV_FILTER);
      if (!path) return;
      await invoke('export_report_csv', { path });
      toast('Saved CSV report');
    })
  );
  $('#rep-pdf').addEventListener('click', () => run(exportPdf));
}

async function startImport() {
  const path = await T.dialog.open({ multiple: false, directory: false, filters: CSV_FILTER });
  if (!path) return;
  const pv = await invoke('preview_import', { path });
  const box = $('#preview');
  const changed = pv.rows.filter((r) => r.action !== 'same');
  box.innerHTML = `
    <div class="card">
      <h2>Preview: ${esc(path.split(/[\\/]/).pop())}</h2>
      <div class="summary-line"><span><span class="badge new">new</span> ${pv.new_count}</span><span><span class="badge update">update</span> ${pv.update_count}</span><span><span class="badge same">no change</span> ${pv.same_count}</span>
        ${pv.new_employees.length ? `<span>New people: ${pv.new_employees.map(esc).join(', ')}</span>` : ''}</div>
      ${pv.warnings.length ? `<div class="warnings"><b>Please check</b><ul>${pv.warnings.map((w) => `<li>${esc(w)}</li>`).join('')}</ul></div>` : ''}
      <div class="toolbar"><button class="btn primary" id="apply" ${changed.length ? '' : 'disabled'}>Import ${changed.length} package${changed.length === 1 ? '' : 's'}</button><button class="btn" id="cancel-imp">Cancel</button>
        <label style="display:flex;gap:6px;align-items:center;margin-left:8px"><input type="checkbox" id="show-same"> Show unchanged rows</label></div>
      <div class="table-wrap" style="max-height:60vh"><table class="preview-table"><thead><tr><th></th><th>Package</th><th>Stage</th><th>Severity</th><th>Notes</th><th>Pipeline</th><th>What changes / what was cleaned up</th></tr></thead>
      <tbody>${pv.rows
        .map(
          (r) => `<tr class="${r.action}" ${r.action === 'same' ? 'style="display:none"' : ''}><td><span class="badge ${r.action}">${r.action === 'same' ? 'same' : r.action}</span></td>
          <td class="name">${esc(r.row.name)}</td><td><span class="dot" style="background:${stageColor(r.row.stage)}"></span>${esc(r.row.stage)}</td><td>${sevPill(r.row.severity)}</td>
          <td class="notes"><div>${esc(r.row.notes)}</div></td><td class="pipe">${esc([r.row.pipeline_version, r.row.pipeline_name].filter(Boolean).join(' '))}</td>
          <td class="fixes-cell">${[...r.changes, ...r.row.fixes].length ? `<ul class="fixes">${[...r.changes, ...r.row.fixes].map((c) => `<li>${esc(c)}</li>`).join('')}</ul>` : ''}</td></tr>`
        )
        .join('')}</tbody></table></div>
    </div>`;
  $('#show-same').addEventListener('change', (e) => $$('tr.same', box).forEach((tr) => (tr.style.display = e.target.checked ? '' : 'none')));
  $('#cancel-imp').addEventListener('click', () => (box.innerHTML = ''));
  $('#apply').addEventListener('click', () =>
    run(async () => {
      const res = await invoke('apply_import', { path });
      await loadAll();
      box.innerHTML = '';
      toast(`Imported: ${res.added} added, ${res.updated} updated${res.employees_added ? `, ${res.employees_added} people added` : ''}`);
      go('packages');
    })
  );
  box.scrollIntoView({ behavior: 'smooth' });
}

// ---------- settings ----------
function renderSettings(main) {
  main.innerHTML = `
    <div class="page-head"><h1>Settings</h1></div>
    <div class="io-grid">
      <div class="card"><h2>Updates</h2><p class="hint">You're on version ${esc(state.meta.version)}. The app checks for a newer version when it starts; you can also check now.</p>
        <div class="actions"><button class="btn primary" id="upd">Check for updates</button></div><p class="hint" id="upd-msg" style="margin-top:10px"></p></div>
      <div class="card"><h2>Back up</h2><p class="hint">Save a copy of all your data to a file you choose, such as OneDrive. Updating the app never touches your data, but backups are still a good habit.</p>
        <div class="actions"><button class="btn" id="bak">Save a backup…</button></div></div>
      <div class="card"><h2>Appearance</h2><p class="hint">Follows your computer's light or dark setting unless you pick one.</p>
        <div class="actions"><select id="theme"><option value="">Match system</option><option value="light">Light</option><option value="dark">Dark</option></select></div></div>
    </div>
    <div class="card"><h2>About</h2><dl class="kv"><dt>Version</dt><dd>${esc(state.meta.version)}</dd><dt>Data file</dt><dd>${esc(state.meta.db_path)}</dd></dl></div>`;
  $('#upd').addEventListener('click', () => checkForUpdates(true));
  $('#bak').addEventListener('click', () =>
    run(async () => {
      const path = await pickSave(`integration-tracker-backup-${today()}.db`, [{ name: 'Backup', extensions: ['db'] }]);
      if (!path) return;
      await invoke('backup_database', { path });
      toast('Backup saved');
    })
  );
  const th = $('#theme');
  th.value = getTheme();
  th.addEventListener('change', () => setTheme(th.value));
}

function getTheme() {
  try { return localStorage.getItem('theme') || ''; } catch { return ''; }
}
function setTheme(v) {
  try { v ? localStorage.setItem('theme', v) : localStorage.removeItem('theme'); } catch {}
  if (v) document.documentElement.dataset.theme = v;
  else delete document.documentElement.dataset.theme;
}

async function checkForUpdates(manual) {
  const msg = (t) => { const el = $('#upd-msg'); if (el) el.textContent = t; };
  try {
    msg('Checking…');
    const update = await T.updater.check();
    if (!update) {
      msg('You have the latest version.');
      if (manual) toast('You have the latest version.');
      return;
    }
    msg(`Version ${update.version} is available.`);
    const ok = await confirmBox(`Version ${update.version} is available (you have ${state.meta.version}).\n\n${update.body || ''}\n\nInstall it now? The app will restart. Your data is kept.`, 'Update available');
    if (!ok) return;
    msg('Downloading…');
    await update.downloadAndInstall();
    await T.process.relaunch();
  } catch (err) {
    msg('Could not check for updates.');
    if (manual) toast('Could not check for updates: ' + (err?.message || err), true);
    else console.warn('update check failed', err);
  }
}

// ---------- start ----------
(async function start() {
  setTheme(getTheme());
  await run(async () => {
    state.meta = await invoke('meta');
    $('#version').textContent = 'v' + state.meta.version;
    await loadAll();
    go(state.packages.length ? 'dashboard' : 'io');
    setTimeout(() => checkForUpdates(false), 4000);
  });
})();
