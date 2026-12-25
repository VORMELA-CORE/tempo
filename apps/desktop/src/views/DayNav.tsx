import { useApp } from "../context";
import { addDays, dayLabel, startOfDay } from "../format";

export function DayNav() {
  const { day, setDay } = useApp();
  const isToday = day === startOfDay(Date.now());
  return (
    <div className="row">
      <button className="btn" aria-label="Previous day" onClick={() => setDay(addDays(day, -1))}>
        ‹
      </button>
      <button className="btn" aria-label="Next day" disabled={isToday} onClick={() => setDay(addDays(day, 1))}>
        ›
      </button>
      <strong>{isToday ? `Today, ${dayLabel(day)}` : dayLabel(day)}</strong>
      {!isToday && (
        <button className="btn" onClick={() => setDay(startOfDay(Date.now()))}>
          Back to today
        </button>
      )}
    </div>
  );
}
