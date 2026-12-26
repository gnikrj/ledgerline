// Tests every "Try to break it" move on the landing page against every scenario it applies to.
// For each pair: the engine still runs, no control fails, the trial balance ties, and the control
// the button promises actually catches more than it did before the break.
// Run from the repo root after playground/build.sh:  node playground/test_breaks.mjs
import fs from "fs";
import vm from "vm";

const ctx = { window: {} };
vm.createContext(ctx);
vm.runInContext(fs.readFileSync("docs/playground/data.js", "utf8"), ctx);
const DATA = ctx.window.LEDGERLINE_DATA;

// the BREAKS list, taken from the page itself so the test can't drift from what visitors click
const src = fs.readFileSync("docs/playground/playground.js", "utf8");
const BREAKS = new Function("DATA", src.slice(src.indexOf("const clone"), src.indexOf("// ---- engine")) + "; return BREAKS;")(DATA);

const { instance } = await WebAssembly.instantiate(fs.readFileSync("docs/playground/ledgerline.wasm"), {});
const w = instance.exports;
const enc = new TextEncoder(), dec = new TextDecoder();
function run(scenario) {
  const req = enc.encode(JSON.stringify({ scenario, policy: DATA.policy }));
  const p = w.alloc(req.length);
  new Uint8Array(w.memory.buffer, p, req.length).set(req);
  const n = w.run(p, req.length);
  w.dealloc(p, req.length);
  return JSON.parse(dec.decode(new Uint8Array(w.memory.buffer, w.out_ptr(), n)));
}

const PROMISE = { dupPayment: "C-05", dupUsage: "C-04", lateUsage: "C-07", creditLimit: "C-01", sameApprover: "C-09", lowConfidence: "C-13", backdatePlan: "C-41", shortPayout: "C-38", failCharge: "C-40", loseUsage: "C-42", strayService: "C-43", quietMeter: "C-44", rejectRecord: "C-45", wrongPrice: "C-48", launchEarly: "C-46" };
const caught = (out, control) => {
  const t = out.tables.exceptions, ci = t.header.indexOf("control"), ki = t.header.indexOf("kind");
  return t.rows.filter((r) => r[ci] === control && r[ki] !== "note").length;
};

let pass = 0, fail = 0, notCaught = [];
const ok = (cond, label) => { if (cond) pass++; else { fail++; console.log("  FAIL " + label); } };

for (const b of BREAKS) {
  ok(PROMISE[b.id], `${b.id} has a promised control in this test`);
  const used = [];
  for (const sc of DATA.scenarios) {
    if (!b.can(sc)) continue;
    used.push(sc.id);
    const before = run(sc);
    const broken = JSON.parse(JSON.stringify(sc));
    b.apply(broken);
    const after = run(broken);
    const tag = `${b.id} on ${sc.id}`;
    ok(after.ok, `${tag}: engine ran (${after.error || ""})`);
    if (!after.ok) continue;
    ok(after.summary.controls_failed === 0, `${tag}: no control failed`);
    ok(after.summary.tb_ties, `${tag}: trial balance ties`);
    const c = PROMISE[b.id];
    if (caught(after, c) > caught(before, c)) pass++;
    else notCaught.push(`${tag}: ${c} caught ${caught(before, c)} before and ${caught(after, c)} after`);
  }
  ok(used.length > 0, `${b.id} applies to at least one scenario`);
  console.log(`  ok   ${b.id.padEnd(14)} ${used.length} scenario(s): ${used.join(" ")}`);
}
for (const n of notCaught) { fail++; console.log("  FAIL promised control did not catch it: " + n); }
console.log(`\n${pass} checks passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
