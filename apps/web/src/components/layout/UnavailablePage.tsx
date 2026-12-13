export function UnavailablePage({
  title,
  milestone,
  note,
}: {
  title: string
  milestone: string
  note: string
}) {
  return (
    <div className="flex h-full items-center justify-center p-8 text-center">
      <div className="max-w-md">
        <h1 className="text-lg font-semibold">{title}</h1>
        <p className="mt-1 text-[13px] uppercase tracking-wider text-[var(--amber)]">
          Planned · {milestone}
        </p>
        <p className="mt-3 text-sm text-[var(--muted)]">{note}</p>
      </div>
    </div>
  )
}
