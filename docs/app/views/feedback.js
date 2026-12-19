// Send feedback: a feature idea, feedback, or something that broke. Nothing is sent from this page:
// it opens a pre-filled GitHub issue (public) or a pre-filled email (private), and the visitor sends it.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  LL.act = LL.act || {}; LL.forms = LL.forms || {};

  const REPO = "https://github.com/gnikrj/ledgerline/issues/new";
  const EMAIL = "jeffrey.r.king@gmail.com";
  const KINDS = [
    { v: "idea", label: "Feature idea", template: "feature_request.yml", prefix: "Idea: ", hint: "Something Ledgerline should do, model or show." },
    { v: "feedback", label: "Feedback", template: "feedback.yml", prefix: "Feedback: ", hint: "What worked, what confused you, what you'd change." },
    { v: "bug", label: "Something broke", template: "bug.yml", prefix: "Broke: ", hint: "A number that looks wrong, a control that misfired, a page that misbehaved." },
  ];

  function context() {
    const M = LL.M, n = LL.state.user.length;
    return `Demo date ${M.today}; ${n} action${n === 1 ? "" : "s"} added in this session.`;
  }
  function read(f) {
    const kind = KINDS.find((k) => k.v === ((f.querySelector("input[name=kind]:checked") || {}).value)) || KINDS[0];
    return { kind, page: U.val(f, "page"), summary: U.val(f, "summary"), details: U.val(f, "details") };
  }
  function check(f, r) {
    const errs = {};
    if (!r.summary) errs.summary = "Give it a short title, a few words is fine.";
    return U.showErrors(f, errs);
  }

  LL.views.feedback = {
    page() {
      const from = LL._fromPage || "";
      const body = `<div class="grid"><div class="col-7"><div class="surface">
        <form data-form="feedbackGithub" novalidate>
          <fieldset class="plan-pick"><legend class="field__label">What kind?</legend>
            ${KINDS.map((k, i) => `<label class="plan-pick__opt"><input type="radio" name="kind" value="${k.v}"${i === 0 ? " checked" : ""}> <span><b>${esc(k.label)}</b><br><span class="muted">${esc(k.hint)}</span></span></label>`).join("")}
          </fieldset>
          ${U.field({ name: "summary", label: "In a few words", html: U.input("summary", { placeholder: "Show the cash forecast next to DSO" }) })}
          ${U.field({ name: "page", label: "Where in Ledgerline", optional: true, html: U.input("page", { value: from, placeholder: "Usage billing, the engine, the landing page" }) })}
          ${U.field({ name: "details", label: "Tell me more", optional: true, html: `<textarea class="input" id="f-details" name="details" rows="5" placeholder="What you'd want to see, and why it matters in real order-to-cash work."></textarea>` })}
          <div class="form-actions"><button class="btn btn--primary" type="submit">Open on GitHub</button><button class="btn btn--secondary" type="button" data-act="feedbackEmail">Email Jeff instead</button></div>
          <p class="muted" style="font-size:var(--text-xs);margin-top:var(--space-3)">Nothing is sent from this page. GitHub opens a pre-filled issue you can edit before posting, and it will be public. Email opens your own mail app and stays private. Either way the demo date and how many actions you added are included, so I can replay what you saw.</p>
        </form></div></div>
        <div class="col-5"><div class="surface"><h2 class="section__title">Where it goes</h2>
          <p>Ideas, feedback and bugs land on the project's <a href="https://github.com/gnikrj/ledgerline/issues">GitHub issues</a>, where you can see what others asked for and what got built.</p>
          <p class="muted">Prefer not to use GitHub? Email works just as well: ${esc(EMAIL)}.</p></div></div></div>`;
      return { title: "Send feedback", work: true, sub: "A feature idea, feedback, or something that broke. Every one gets read.", body };
    },
  };

  LL.forms.feedbackGithub = function (f) {
    const r = read(f);
    if (!check(f, r)) return;
    const q = new URLSearchParams({ template: r.kind.template, title: r.kind.prefix + r.summary, page: r.page, details: [r.details, "", context()].join("\n").trim() });
    window.open(`${REPO}?${q.toString()}`, "_blank", "noopener");
  };

  LL.act.feedbackEmail = function (el) {
    const f = el.closest("form"), r = read(f);
    if (!check(f, r)) return;
    const head = [`Kind: ${r.kind.label}`].concat(r.page ? [`Where: ${r.page}`] : []);
    const body = head.concat(["", r.details || "", "", context()]).join("\n").replace(/\n{3,}/g, "\n\n");
    location.href = `mailto:${EMAIL}?subject=${encodeURIComponent("Ledgerline " + r.kind.label.toLowerCase() + ": " + r.summary)}&body=${encodeURIComponent(body)}`;
  };
})();
