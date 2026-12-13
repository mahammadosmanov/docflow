-- Disposable local PostgreSQL ONLY. No real Supabase credentials or data.
create role authenticated;
create role anon;
create schema auth;
create schema storage;
create table auth.users(id uuid primary key);
insert into auth.users values ('11111111-1111-1111-1111-111111111111');
create function auth.uid() returns uuid language sql as $$ select '11111111-1111-1111-1111-111111111111'::uuid $$;
create table public.app_users(id uuid primary key, allowed boolean, is_admin boolean);
insert into public.app_users select id,true,true from auth.users;
create function public.is_allowed() returns boolean language sql as $$ select true $$;
create table storage.objects(bucket_id text, name text);
alter table storage.objects enable row level security;
grant usage on schema storage to authenticated;
grant select, insert on storage.objects to authenticated;
create table storage.buckets(id text primary key,name text,public boolean,file_size_limit int,allowed_mime_types text[]);
alter default privileges in schema public grant all on tables to authenticated, anon;
alter default privileges in schema public grant execute on functions to authenticated, anon;
grant usage on schema auth to authenticated;