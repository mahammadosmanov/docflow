-- DocFlow release test reports: a narrow read function (ADR 0068).
--
-- Run once in the Supabase SQL editor after docs/supabase_auth.sql. Idempotent.
--
-- The app stores a report as one public.history row with op_id 'app.self_test'.
-- That needs no change here. This function lets the release tool read only those
-- rows, without a user account, a password or a service-role key. It returns no
-- e-mail, user or device. The caller must know a random 256-bit key; only its
-- SHA-256 is stored below. To replace the key, change the hash and run this again.

create or replace function public.self_test_reports(p_key text, p_limit integer default 20)
returns table (created_at timestamptz, run_id text, report text)
language sql security definer stable set search_path = '' as $$
  select h.created_at, h.journal_id, h.summary
    from public.history h
   where pg_catalog.encode(
           pg_catalog.sha256(pg_catalog.convert_to(p_key, 'UTF8')), 'hex'
         ) = 'aa8785f9f5e275fb1ff74f3409137b0481b82d29724d9c7bd1744f27935fa0b7'
     and h.op_id = 'app.self_test'
   order by h.created_at desc
   limit least(greatest(coalesce(p_limit, 20), 1), 100)
$$;

revoke all on function public.self_test_reports(text, integer) from public;
grant execute on function public.self_test_reports(text, integer) to anon, authenticated;
