import type { InstallPlan } from "../lib/plan";
import { useEffect, useState } from "react";
import { COMPUTER, isLinux, isMac } from "../lib/os";
import { invoke } from "../lib/invoke";

interface Props {
  plan: InstallPlan;
  onEdit: (stepId: "welcome" | "components" | "mysql") => void;
}

export function Review({ plan, onEdit }: Props) {
  const adminSteps = plan.steps.filter((s) => s.admin).length;
  const confirmSteps = plan.steps.filter((s) => s.confirm).length;

  return (
    <>
      <p className="lede">
        Check everything before installing. Nothing has been changed on this {COMPUTER} yet.
      </p>

      <div className="review">
        <ReviewSection title="Folders" onEdit={() => onEdit("welcome")}>
          <dl className="facts">
            <dt>Install folder</dt>
            <dd>
              <code>{plan.installRoot}</code>
            </dd>
            <dt>Projects folder</dt>
            <dd>
              <code>{plan.wwwDir}</code>
            </dd>
          </dl>
        </ReviewSection>

        <ReviewSection title="Components" onEdit={() => onEdit("components")}>
          <ul className="plan-components">
            {plan.components.map((c) => (
              <li key={c.id}>
                <span className="plan-name">{c.name}</span>
                <span className="plan-action">
                  {c.action === "install" ? "Install " : "Use existing "}
                  <span className="plan-version">{c.version ?? "latest stable"}</span>
                  {c.action === "use-existing" && c.source && (
                    <span className="muted"> ({c.source})</span>
                  )}
                </span>
                <code className="plan-path" title={c.path}>
                  {c.path}
                </code>
              </li>
            ))}
          </ul>
        </ReviewSection>

        {plan.mysql && (
          <ReviewSection title="MySQL" onEdit={() => onEdit("mysql")}>
            <dl className="facts">
              <dt>Port</dt>
              <dd>{plan.mysql.port}</dd>
              <dt>Root password</dt>
              <dd>{plan.mysql.hasPassword ? "Set (hidden)" : "None"}</dd>
              {plan.mysql.dataDir && (
                <>
                  <dt>Data folder</dt>
                  <dd>
                    <code>{plan.mysql.dataDir}</code>
                  </dd>
                </>
              )}
              {plan.mysql.mode === "new" && (
                <>
                  <dt>Start with NexDB</dt>
                  <dd>{plan.mysql.autostart ? "Yes" : "No"}</dd>
                </>
              )}
            </dl>
          </ReviewSection>
        )}

        {isLinux && <LinuxPortCard />}

        <section aria-labelledby="steps-heading">
          <h2 id="steps-heading">What happens next</h2>
          <ol className="plan-steps">
            {plan.steps.map((s) => (
              <li key={s.id}>
                {s.title}
                {s.admin && <span className="tag tag-admin">Admin</span>}
                {s.confirm && <span className="tag tag-admin">{isMac ? "macOS asks" : "Windows asks"}</span>}
              </li>
            ))}
          </ol>
          <p className="hint">
            {[
              adminSteps === 0
                ? "No administrator approval needed."
                : `${adminSteps} step${adminSteps > 1 ? "s" : ""} need${adminSteps > 1 ? "" : "s"} administrator approval.`,
              confirmSteps > 0 &&
                `${isMac ? "macOS asks for your Mac password to trust" : "Windows will ask you to confirm trusting"} the local certificate; it only covers .test and localhost.`,
            ]
              .filter(Boolean)
              .join(" ")}
          </p>
        </section>
      </div>
    </>
  );
}

function ReviewSection({
  title,
  onEdit,
  children,
}: {
  title: string;
  onEdit: () => void;
  children: React.ReactNode;
}) {
  const id = `review-${title.toLowerCase()}`;
  return (
    <section aria-labelledby={id}>
      <div className="section-head">
        <h2 id={id}>{title}</h2>
        <button className="btn btn-quiet" onClick={onEdit} aria-label={`Edit ${title}`}>
          Edit
        </button>
      </div>
      <div className="review-box">{children}</div>
    </section>
  );
}

/**
 * Linux: normal programs can't use ports below 1024. One password prompt lets NexDB's web
 * servers use port 80 (and 443) for good; without it sites open on port 8080.
 */
function LinuxPortCard() {
  const [state, setState] = useState<"checking" | "open" | "closed" | "asking" | "declined">("checking");
  useEffect(() => {
    invoke<boolean>("linux_low_ports")
      .then((ok) => setState(ok ? "open" : "closed"))
      .catch(() => setState("closed"));
  }, []);
  const allow = () => {
    setState("asking");
    invoke("linux_allow_low_ports")
      .then(() => setState("open"))
      .catch(() => setState("declined"));
  };
  if (state === "checking") return null;
  return (
    <section aria-labelledby="linux-port-heading">
      <h2 id="linux-port-heading">Web address</h2>
      {state === "open" && <p>Your sites open as <code>http://myshop.test</code> (port 80).</p>}
      {(state === "closed" || state === "asking") && (
        <>
          <p>
            Linux lets only system programs use port 80. Allow NexDB once, and your sites open as{" "}
            <code>http://myshop.test</code>. Ubuntu asks for your password one time.
          </p>
          <button type="button" className="btn" onClick={allow} disabled={state === "asking"}>
            {state === "asking" ? "Waiting for your password…" : "Let NexDB use port 80"}
          </button>
        </>
      )}
      {state === "declined" && (
        <p role="status">
          NexDB will use port 8080, so your sites open as <code>http://myshop.test:8080</code>.{" "}
          <button type="button" className="btn-quiet" onClick={allow}>
            Try port 80 again
          </button>
        </p>
      )}
    </section>
  );
}
