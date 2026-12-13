-- DocFlow shared document templates (ADR 0055).
--
-- Run once in the Supabase SQL editor after docs/supabase_auth.sql. The file is
-- idempotent: running it again repairs missing pieces without losing data.
--
-- Rules enforced here, not in the app:
--  * Approved users (is_allowed) read published templates and their files.
--  * Admins and granted editors (is_template_editor) create drafts, upload
--    files and publish. Nobody else can write.
--  * A published version is immutable: its file, checksum and field map never
--    change. Corrections are new versions. Storage objects are insert-only.

begin;

-- ---------------------------------------------------------------- editor role
alter table public.app_users
  add column if not exists can_edit_templates boolean not null default false;

create or replace function public.is_template_editor()
returns boolean language sql security definer stable set search_path = '' as $$
  select coalesce((select u.allowed and (u.is_admin or u.can_edit_templates)
                   from public.app_users u
                   where u.id = (select auth.uid())), false)
$$;

revoke all on function public.is_template_editor() from public;
grant execute on function public.is_template_editor() to authenticated;

-- ---------------------------------------------------------------- tables
create table if not exists public.doc_templates (
  id              uuid primary key default gen_random_uuid(),
  code            text not null,
  title           text not null,
  discipline      text not null default 'GEN',
  file_kind       text not null check (file_kind in ('xlsx', 'docx')),
  current_version integer,
  archived        boolean not null default false,
  created_by      uuid references auth.users(id) default auth.uid(),
  created_at      timestamptz not null default now(),
  updated_at      timestamptz not null default now(),
  constraint doc_templates_code_ok check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{1,63}$'),
  constraint doc_templates_title_ok check (length(trim(title)) between 1 and 200),
  constraint doc_templates_discipline_ok check (discipline ~ '^[A-Z]{2,8}$')
);

-- 1.63.0: an operator-defined folder path such as 'Concrete/Civil' (up to three
-- levels). Empty means none. Older clients ignore the column.
alter table public.doc_templates
  add column if not exists category text not null default '';

do $$ begin
  alter table public.doc_templates add constraint doc_templates_category_ok
    check (category = '' or category ~ '^[^/\\:*?"<>|[:cntrl:]]{1,40}(/[^/\\:*?"<>|[:cntrl:]]{1,40}){0,2}$');
exception when duplicate_object then null; end $$;

create unique index if not exists doc_templates_code_key
  on public.doc_templates (upper(code));

create table if not exists public.doc_template_versions (
  id            uuid primary key default gen_random_uuid(),
  template_id   uuid not null references public.doc_templates(id) on delete restrict,
  version       integer not null check (version > 0),
  status        text not null default 'draft'
                check (status in ('draft', 'published', 'retired')),
  file_sha256   text not null check (file_sha256 ~ '^[0-9a-f]{64}$'),
  file_size     integer not null check (file_size between 1 and 20971520),
  storage_path  text not null,
  field_map     jsonb not null default '{"schema":1,"fields":[]}'::jsonb,
  note          text not null default '' check (length(note) <= 1000),
  created_by    uuid references auth.users(id) default auth.uid(),
  created_at    timestamptz not null default now(),
  published_at  timestamptz,
  unique (template_id, version)
);

-- ADR 0061: existing drafts start at revision one. Stop on ambiguous legacy
-- drafts rather than silently choosing one or dropping another editor's work.
alter table public.doc_template_versions
  add column if not exists revision integer not null default 1 check (revision > 0);
create unique index if not exists doc_template_one_draft
  on public.doc_template_versions(template_id) where status = 'draft';

-- Published versions are immutable; only the status may move to 'retired'.
create or replace function public.doc_template_versions_guard()
returns trigger language plpgsql set search_path = '' as $$
begin
  if old.status <> 'draft' then
    if new.revision is distinct from old.revision
       or new.file_sha256 is distinct from old.file_sha256
       or new.file_size is distinct from old.file_size
       or new.storage_path is distinct from old.storage_path
       or new.field_map is distinct from old.field_map
       or new.version is distinct from old.version
       or new.template_id is distinct from old.template_id
       or (old.status = 'retired' and new.status <> 'retired')
       or (old.status = 'published' and new.status not in ('published', 'retired')) then
      raise exception 'published_version_immutable' using errcode = '42501';
    end if;
  end if;
  -- Never silently discard pending checks when rewriting a map.
  if old.status = 'draft' and old.field_map ? 'replacementChecks'
     and not (new.field_map ? 'replacementChecks')
     and old.field_map->'replacementChecks' <> '[]'::jsonb then
    if jsonb_typeof(old.field_map->'replacementChecks') <> 'array' then
      raise exception 'invalid_template_replacement_checks' using errcode = '22023';
    end if;
    if exists (
      select 1 from jsonb_array_elements(old.field_map->'replacementChecks') as checks(value)
      where checks.value->>'status' is distinct from 'found'
    ) then
      raise exception 'template_replacement_pending' using errcode = '22023';
    end if;
  end if;
  if new.field_map ? 'replacementChecks' then
    if jsonb_typeof(new.field_map->'replacementChecks') <> 'array' then
      raise exception 'invalid_template_replacement_checks' using errcode = '22023';
    end if;
    if new.status = 'published' and exists (
      select 1 from jsonb_array_elements(new.field_map->'replacementChecks') as checks(value)
      where checks.value->>'status' is distinct from 'found'
    ) then
      raise exception 'template_replacement_pending' using errcode = '22023';
    end if;
  end if;
  return new;
end $$;

drop trigger if exists doc_template_versions_guard on public.doc_template_versions;
create trigger doc_template_versions_guard
  before update on public.doc_template_versions
  for each row execute function public.doc_template_versions_guard();

create or replace function public.create_template_draft(
  p_template_id uuid, p_field_map jsonb, p_metadata jsonb, p_file jsonb
) returns jsonb language plpgsql security definer set search_path = '' as $$
declare
  v public.doc_template_versions;
  t public.doc_templates;
begin
  if not public.is_template_editor() then
    raise exception 'not_template_editor' using errcode = '42501';
  end if;
  if jsonb_typeof(p_field_map) is distinct from 'object' then
    raise exception 'invalid_template_map' using errcode = '22023';
  end if;
  insert into public.doc_templates(id, code, title, discipline, category, file_kind)
    values (p_template_id, p_metadata->>'code', p_metadata->>'title', p_metadata->>'discipline',
            p_metadata->>'category', p_metadata->>'file_kind') returning * into t;
  insert into public.doc_template_versions(template_id, version, field_map, file_sha256, file_size, storage_path)
    values (t.id, 1, p_field_map, p_file->>'file_sha256', (p_file->>'file_size')::integer,
            p_file->>'storage_path') returning * into v;
  return jsonb_build_object('version',v,'template',t);
end $$;

-- Every writer locks the same draft first. The revision covers the file,
-- field map (including replacement checks) and editable template identity.
create or replace function public.save_template_draft(
  p_version_id uuid, p_revision integer, p_field_map jsonb, p_metadata jsonb, p_file jsonb
) returns jsonb language plpgsql security definer set search_path = '' as $$
declare
  v public.doc_template_versions;
  t public.doc_templates;
begin
  if not public.is_template_editor() then
    raise exception 'not_template_editor' using errcode = '42501';
  end if;
  select * into v from public.doc_template_versions
    where id=p_version_id and status='draft' and revision=p_revision for update;
  if not found then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
  select * into t from public.doc_templates where id=v.template_id and not archived for update;
  if not found or v.version <= t.current_version then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
  if jsonb_typeof(p_field_map) is distinct from 'object' then
    raise exception 'invalid_template_map' using errcode = '22023';
  end if;
  if p_metadata is not null then
    update public.doc_templates set code=p_metadata->>'code', title=p_metadata->>'title',
      discipline=p_metadata->>'discipline', category=p_metadata->>'category', updated_at=now()
      where id=t.id returning * into t;
  end if;
  update public.doc_template_versions set
    field_map=p_field_map, revision=v.revision+1,
    file_sha256=case when p_file is null then v.file_sha256 else p_file->>'file_sha256' end,
    file_size=case when p_file is null then v.file_size else (p_file->>'file_size')::integer end,
    storage_path=case when p_file is null then v.storage_path else p_file->>'storage_path' end
    where id=v.id returning * into v;
  return jsonb_build_object('version',v,'template',t);
end $$;

-- Lock in save/publish order. A code can be renamed and reused by another template.
create or replace function public.archive_template(p_template_id uuid, p_version_id uuid, p_revision integer)
returns void language plpgsql security definer set search_path = '' as $$
declare draft_version integer;
begin
  if not public.is_template_editor() then
    raise exception 'not_template_editor' using errcode = '42501';
  end if;
  select version into draft_version from public.doc_template_versions
    where id=p_version_id and template_id=p_template_id and status='draft' and revision=p_revision
    for update;
  if not found then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
  update public.doc_templates set archived=true, updated_at=now()
    where id=p_template_id and not archived and (current_version is null or current_version < draft_version);
  if not found then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
end $$;

-- Remove the old overload: a UUID alone is never permission to publish.
drop function if exists public.publish_template_version(uuid);
create or replace function public.publish_template_version(p_version_id uuid, p_revision integer)
returns integer language plpgsql security definer set search_path = '' as $$
declare v public.doc_template_versions;
begin
  if not public.is_template_editor() then
    raise exception 'not_template_editor' using errcode = '42501';
  end if;
  update public.doc_template_versions set status='published', published_at=now()
    where id=p_version_id and status='draft' and revision=p_revision returning * into v;
  if not found then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
  update public.doc_templates set current_version=v.version, updated_at=now()
    where id=v.template_id and not archived and (current_version is null or current_version < v.version);
  if not found then
    raise exception 'draft_changed' using errcode = 'PT412';
  end if;
  return v.version;
end $$;

revoke all on function public.create_template_draft(uuid,jsonb,jsonb,jsonb),
  public.save_template_draft(uuid,integer,jsonb,jsonb,jsonb),
  public.archive_template(uuid,uuid,integer),
  public.publish_template_version(uuid,integer) from public, anon;
grant execute on function public.create_template_draft(uuid,jsonb,jsonb,jsonb),
  public.save_template_draft(uuid,integer,jsonb,jsonb,jsonb),
  public.archive_template(uuid,uuid,integer),
  public.publish_template_version(uuid,integer) to authenticated;

-- ---------------------------------------------------------------- manifest
-- One read tells a client everything it needs to decide what to download.
create or replace view public.doc_template_manifest
with (security_invoker = true) as
select t.id          as template_id,
       t.code,
       t.title,
       t.discipline,
       t.file_kind,
       v.id          as version_id,
       v.version,
       v.file_sha256,
       v.file_size,
       v.storage_path,
       v.field_map,
       v.published_at,
       t.updated_at,
       t.category
  from public.doc_templates t
  join public.doc_template_versions v
    on v.template_id = t.id and v.version = t.current_version
 where not t.archived and v.status = 'published';

-- ---------------------------------------------------------------- RLS
alter table public.doc_templates enable row level security;
alter table public.doc_template_versions enable row level security;

drop policy if exists doc_templates_select on public.doc_templates;
create policy doc_templates_select on public.doc_templates for select to authenticated
  using ( (select public.is_allowed()) );

drop policy if exists doc_templates_insert on public.doc_templates;

drop policy if exists doc_templates_update on public.doc_templates;

drop policy if exists doc_template_versions_select on public.doc_template_versions;
create policy doc_template_versions_select on public.doc_template_versions for select to authenticated
  using ( (select public.is_allowed())
          and (status <> 'draft' or (select public.is_template_editor())) );

drop policy if exists doc_template_versions_insert on public.doc_template_versions;
create policy doc_template_versions_insert on public.doc_template_versions for insert to authenticated
  with check ( (select public.is_template_editor()) and status = 'draft' );

drop policy if exists doc_template_versions_update on public.doc_template_versions;
-- No direct update bypass (including older clients); archive is one-way.
revoke all on public.doc_templates, public.doc_template_versions from public, anon, authenticated;
grant select on public.doc_templates, public.doc_template_versions, public.doc_template_manifest to authenticated;
revoke update(archived) on public.doc_templates from public, anon, authenticated;
grant insert(template_id,version,status,file_sha256,file_size,storage_path,field_map)
  on public.doc_template_versions to authenticated;

-- No delete policies: templates and versions are archived or retired, never deleted.

-- ---------------------------------------------------------------- storage
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('doc-templates', 'doc-templates', false, 20971520,
        array['application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
              'application/vnd.openxmlformats-officedocument.wordprocessingml.document'])
on conflict (id) do update
  set public = false,
      file_size_limit = excluded.file_size_limit,
      allowed_mime_types = excluded.allowed_mime_types;

drop policy if exists doc_templates_objects_read on storage.objects;
create policy doc_templates_objects_read on storage.objects for select to authenticated
  using (bucket_id = 'doc-templates' and (select public.is_allowed())
    and ((select public.is_template_editor()) or exists (
      select 1 from public.doc_template_manifest m where m.storage_path = storage.objects.name
    )));

drop policy if exists doc_templates_objects_insert on storage.objects;
create policy doc_templates_objects_insert on storage.objects for insert to authenticated
  with check ( bucket_id = 'doc-templates' and (select public.is_template_editor()) );

-- No update or delete policies on template objects: uploads are immutable.

notify pgrst, 'reload schema';
commit;

-- ---------------------------------------------------------------- admin notes
-- Grant template editing to a user (run as an admin in the SQL editor, or use
-- the DocFlow admin screen once it offers the toggle):
--   update public.app_users set can_edit_templates = true where email = '<email>';
