import { REPOSITORY_URL } from "../demo";
import { PAGE_BUILD } from "../version";

function formatTime(time: string | null): string {
  return time ? new Date(time).toLocaleString() : "unknown";
}

/** The demo's Version section: the commit it was built from and when, as Settings' VersionSettings
    shows the builds of the page and server, which the demo has no server for. */
export default function DemoVersion() {
  const info = __DEMO_BUILD__;
  const commit = info?.commit ?? null;

  return (
    <section className="settings-section">
      <div className="section-label">Version</div>
      <dl
        style={{
          display: "grid",
          gridTemplateColumns: "auto 1fr",
          gap: "4px 12px",
          margin: 0,
          fontSize: 13,
        }}
      >
        <dt>Spares</dt>
        <dd style={{ margin: 0 }}>{info?.version ?? "unknown"}</dd>
        <dt>Commit</dt>
        <dd style={{ margin: 0 }}>
          {commit ? (
            <>
              <a
                href={`${REPOSITORY_URL}/commit/${commit}`}
                target="_blank"
                rel="noreferrer"
              >
                <code>{commit.slice(0, 12)}</code>
              </a>
              , committed {formatTime(info?.committed ?? null)}
            </>
          ) : (
            "unknown"
          )}
        </dd>
        <dt>Built</dt>
        <dd style={{ margin: 0 }}>{formatTime(info?.built ?? null)}</dd>
        <dt>This page</dt>
        <dd style={{ margin: 0 }}>
          <code>{PAGE_BUILD ?? "development"}</code>
        </dd>
      </dl>
    </section>
  );
}
