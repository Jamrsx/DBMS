/** NexProbe, NexDB's API tester, in its own window. */
export function ProbePage({ project }: { project: string | null }) {
  return (
    <main className="probe-window">
      <h1>NexProbe{project ? ` · ${project}` : ""}</h1>
    </main>
  );
}
