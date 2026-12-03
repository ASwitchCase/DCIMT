/* PDF status report, drawn with jsPDF + AutoTable (bundled in ui/vendor). */
'use strict';

// Stage colours for print (light theme values).
const PRINT_STAGE_RGB = [
  [37, 125, 224], [244, 114, 48], [0, 184, 148], [236, 70, 71],
  [106, 76, 226], [238, 127, 172], [0, 138, 23],
];

async function exportPdf() {
  const path = await T.dialog.save({
    defaultPath: `integration-report-${today()}.pdf`,
    filters: [{ name: 'PDF', extensions: ['pdf'] }],
  });
  if (!path) return;
  const [a, pkgs] = await Promise.all([invoke('analytics'), invoke('list_packages')]);
  const doc = buildPdf(a, pkgs);
  const bytes = Array.from(new Uint8Array(doc.output('arraybuffer')));
  await invoke('save_bytes', { path, bytes });
  toast('Saved PDF report');
}

function buildPdf(a, pkgs) {
  const { jsPDF } = window.jspdf;
  const autoTable = window.autoTable;
  const doc = new jsPDF({ orientation: 'landscape', unit: 'pt', format: 'letter' });
  const W = doc.internal.pageSize.getWidth();
  const M = 40;
  const stages = state.meta.stages;
  const ink = [25, 25, 25], ink2 = [92, 99, 112], line = [225, 228, 234];
  const generated = new Date().toLocaleString();

  // Title
  doc.setFont('helvetica', 'bold').setFontSize(20).setTextColor(...ink);
  doc.text('Integration Status Report', M, 52);
  doc.setFont('helvetica', 'normal').setFontSize(10).setTextColor(...ink2);
  doc.text(`Generated ${generated}`, M, 70);

  // KPI tiles
  const pct = a.total ? Math.round((a.done / a.total) * 100) : 0;
  const kpis = [
    ['Total packages', String(a.total)],
    ['Done (no issues)', `${a.done}  (${pct}%)`],
    ['Still open', String(a.open)],
    ['Blocked', String(a.blocked)],
    ['High severity, open', String(a.high_open)],
    ['Open, nobody assigned', String(a.unassigned_open)],
  ];
  const tileW = (W - 2 * M - 5 * 10) / 6;
  kpis.forEach(([label, value], i) => {
    const x = M + i * (tileW + 10), y = 86;
    doc.setDrawColor(...line).setFillColor(255, 255, 255).roundedRect(x, y, tileW, 54, 6, 6, 'FD');
    doc.setFontSize(9).setTextColor(...ink2).text(label, x + 10, y + 18);
    doc.setFont('helvetica', 'bold').setFontSize(18).setTextColor(...ink).text(value, x + 10, y + 42);
    doc.setFont('helvetica', 'normal');
  });

  // Progress bar
  let y = 160;
  doc.setFillColor(240, 242, 245).roundedRect(M, y, W - 2 * M, 8, 4, 4, 'F');
  if (pct > 0) doc.setFillColor(...PRINT_STAGE_RGB[6]).roundedRect(M, y, ((W - 2 * M) * pct) / 100, 8, 4, 4, 'F');
  y += 28;

  // Stage bar chart (left) and workload table (right)
  doc.setFont('helvetica', 'bold').setFontSize(12).setTextColor(...ink).text('Packages by stage', M, y);
  doc.setFont('helvetica', 'normal');
  const chartW = (W - 2 * M) / 2 - 20;
  const labelW = 130;
  const maxC = Math.max(1, ...a.by_stage.map((s) => s.count));
  a.by_stage.forEach((s, i) => {
    const by = y + 14 + i * 20;
    doc.setFontSize(9).setTextColor(...ink).text(s.label, M, by + 10);
    const bw = ((chartW - labelW - 30) * s.count) / maxC;
    if (bw > 0) doc.setFillColor(...PRINT_STAGE_RGB[i]).rect(M + labelW, by + 2, Math.max(bw, 2), 11, 'F');
    doc.setTextColor(...ink2).text(String(s.count), M + labelW + bw + 6, by + 10);
  });

  const rightX = M + chartW + 40;
  doc.setFont('helvetica', 'bold').setFontSize(12).setTextColor(...ink).text('Workload by person', rightX, y);
  const doneIdx = stages.indexOf(state.meta.done_stage);
  autoTable(doc, {
    startY: y + 8,
    margin: { left: rightX, right: M },
    head: [['Person', ...['Open', 'Done', 'Total'].map((t) => ({ content: t, styles: { halign: 'right' } }))]],
    body: a.by_employee.length
      ? a.by_employee.map((e) => [e.name, e.total - e.by_stage[doneIdx], e.by_stage[doneIdx], e.total])
      : [['Nobody assigned yet', '', '', '']],
    theme: 'plain',
    styles: { fontSize: 9, cellPadding: 4, textColor: ink },
    headStyles: { textColor: ink2, fontStyle: 'bold', lineWidth: { bottom: 0.75 }, lineColor: line },
    bodyStyles: { lineWidth: { bottom: 0.5 }, lineColor: line },
    columnStyles: { 1: { halign: 'right' }, 2: { halign: 'right' }, 3: { halign: 'right' } },
  });

  // Needs attention
  let startY = Math.max(y + 14 + stages.length * 20 + 20, doc.lastAutoTable.finalY + 24);
  const names = (p) => p.assignees.map((x) => x.name).join(', ');
  if (a.attention.length) {
    doc.setFont('helvetica', 'bold').setFontSize(12).setTextColor(...ink).text('Needs attention (blocked or high severity)', M, startY);
    autoTable(doc, {
      startY: startY + 8,
      margin: { left: M, right: M },
      head: [['Package', 'Stage', 'Severity', 'Assigned', 'Notes']],
      body: a.attention.map((p) => [p.name, p.stage, p.severity || '-', names(p) || 'Nobody', p.notes]),
      ...tableStyle(ink, ink2, line),
      columnStyles: { 0: { cellWidth: 150, fontStyle: 'bold' }, 1: { cellWidth: 110 }, 2: { cellWidth: 60 }, 3: { cellWidth: 100 } },
    });
    startY = doc.lastAutoTable.finalY + 24;
  }

  // All packages, grouped by stage
  doc.addPage();
  doc.setFont('helvetica', 'bold').setFontSize(14).setTextColor(...ink).text('All packages by stage', M, 50);
  const body = [];
  stages.forEach((st, i) => {
    const group = pkgs.filter((p) => p.stage === st);
    if (!group.length) return;
    body.push([{ content: `${st}  (${group.length})`, colSpan: 6, styles: { fontStyle: 'bold', fillColor: [240, 242, 245], textColor: ink }, stageIdx: i }]);
    group.forEach((p) => body.push([p.name, p.severity || '-', names(p) || '-', p.notes, [p.pipeline_version, p.pipeline_name].filter(Boolean).join(' '), (p.updated_at || '').slice(0, 10)]));
  });
  autoTable(doc, {
    startY: 62,
    margin: { left: M, right: M, top: 40 },
    head: [['Package', 'Severity', 'Assigned', 'Notes', 'Pipeline', 'Updated']],
    body,
    ...tableStyle(ink, ink2, line),
    columnStyles: { 0: { cellWidth: 160, fontStyle: 'bold' }, 1: { cellWidth: 55 }, 2: { cellWidth: 100 }, 4: { cellWidth: 140 }, 5: { cellWidth: 62 } },
    didDrawCell: (data) => {
      const raw = data.cell.raw;
      if (data.section === 'body' && raw && raw.stageIdx !== undefined && data.column.index === 0) {
        doc.setFillColor(...PRINT_STAGE_RGB[raw.stageIdx]).rect(data.cell.x, data.cell.y, 3, data.cell.height, 'F');
      }
    },
  });

  // Footer on every page
  const pages = doc.getNumberOfPages();
  for (let i = 1; i <= pages; i++) {
    doc.setPage(i);
    doc.setFont('helvetica', 'normal').setFontSize(8).setTextColor(...ink2);
    const H = doc.internal.pageSize.getHeight();
    doc.text(`Integration Status Report · ${generated}`, M, H - 20);
    doc.text(`Page ${i} of ${pages}`, W - M, H - 20, { align: 'right' });
  }
  return doc;
}

function tableStyle(ink, ink2, line) {
  return {
    theme: 'plain',
    styles: { fontSize: 8.5, cellPadding: 4, textColor: ink, overflow: 'linebreak', valign: 'top' },
    headStyles: { textColor: ink2, fontStyle: 'bold', lineWidth: { bottom: 0.75 }, lineColor: line },
    bodyStyles: { lineWidth: { bottom: 0.5 }, lineColor: line },
  };
}
