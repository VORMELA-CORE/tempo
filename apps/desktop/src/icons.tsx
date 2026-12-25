/** Line icons drawn for Tempo. Decorative: every use sits beside a text label. */
const PATHS = {
  today: "M10 3a7 7 0 1 1-7 7M10 6.5a3.5 3.5 0 1 1-3.5 3.5M3 10h.01",
  timeline: "M3 5h9M7 10h10M3 15h6M12 15h5",
  projects: "M3 6.5V15a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V7.5a1 1 0 0 0-1-1h-6L8.5 4.5H4a1 1 0 0 0-1 1z",
  apps: "M4 4h4.5v4.5H4zM11.500 4H16v4.5h-4.500zM4 11.500h4.500V16H4zM11.500 11.500H16V16h-4.500z",
  screenshots: "M3 5.5h14v9H3zM7 17h6M10 14.5V17",
  performance: "M3 13.500l4-4.500 3 3 6.500-7M12.500 5H17v4.500",
  reports: "M4 16v-5M10 16V4M16 16V8",
  privacy: "M10 3l6 2.5v4.2c0 3.6-2.5 6.1-6 7.3-3.5-1.2-6-3.7-6-7.3V5.5zM7.500 10l1.800 1.800L13 8.200",
  settings: "M3 6h8M15 6h2M3 14h2M9 14h8M13 4v4M7 12v4",
};

export function Icon({ name }: { name: keyof typeof PATHS }) {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

/** The VT mark. The same coordinates as scripts/brand/make_logo.py. */
export function Mark({ height = 21 }: { height?: number }) {
  return (
    <svg className="mark" width={(height * 216) / 150} height={height} viewBox="0 0 216 150" aria-hidden="true">
      <path fill="var(--t-mark-v)" d="M0 0H40L104 91.4V148.6Z" />
      <path fill="var(--t-text)" d="M57 0H216L193.6 32H142V105.7L111 150V32H79.4Z" />
      <path fill="var(--t-mark-f)" d="M149 40H188L149 95.7Z" />
    </svg>
  );
}
