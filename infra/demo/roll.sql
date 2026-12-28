-- Moves the sample data forward to today, so "expires in 7 days" stays true, and keeps the
-- shared session alive. start.sh runs it at every start and hourly, in one transaction.
CREATE TEMP TABLE shift AS
  SELECT (now() AT TIME ZONE 'Asia/Jakarta')::date - day AS days FROM demo;
UPDATE demo SET day = day + days FROM shift;
UPDATE items SET purchased_on = purchased_on + days,
  created_at = created_at + make_interval(days => days),
  updated_at = updated_at + make_interval(days => days) FROM shift;
UPDATE documents SET created_at = created_at + make_interval(days => days),
  updated_at = updated_at + make_interval(days => days) FROM shift;
UPDATE warranties SET start_date = start_date + days, end_date = end_date + days,
  created_at = created_at + make_interval(days => days),
  updated_at = updated_at + make_interval(days => days) FROM shift;
UPDATE reminders SET scheduled_for = scheduled_for + days,
  delivered_at = delivered_at + make_interval(days => days),
  created_at = created_at + make_interval(days => days) FROM shift;
UPDATE sessions SET created_at = now(), last_seen_at = now(), expires_at = now() + interval '1 day'
  WHERE token_hash = sha256('demo');
