-- Run after template_fixture.sql and docs/supabase_templates.sql in a disposable database.
insert into public.doc_templates(id, code, title, file_kind)
values ('22222222-2222-2222-2222-222222222222','AA','Initial','docx');
insert into public.doc_template_versions(id,template_id,version,file_sha256,file_size,storage_path)
select '33333333-3333-3333-3333-333333333333',id,1,repeat('a',64),10,'old.docx' from public.doc_templates where code='AA';
insert into storage.objects values ('other-bucket','new.docx');
set role authenticated;
-- Storage uploads precede the SQL transaction, even when create fails.
insert into storage.objects(bucket_id,name) values
  ('doc-templates','old.docx'), ('doc-templates','new.docx'),
  ('doc-templates','bad.docx'), ('doc-templates','reuse.docx');
do $$
declare
  v uuid := '33333333-3333-3333-3333-333333333333';
  result jsonb;
  meta jsonb := '{"code":"AB","title":"Saved","discipline":"ELE","category":"Test"}';
  m jsonb := '{"schema":1,"fields":[]}';
begin
  result := public.create_template_draft(gen_random_uuid(),m,
    meta || '{"code":"CC","file_kind":"docx"}',
    jsonb_build_object('file_sha256',repeat('c',64),'file_size',1,'storage_path','new.docx'));
  assert result->'version'->>'revision'='1' and result->'template'->>'code'='CC';
  begin
    perform public.create_template_draft(gen_random_uuid(),m,
      meta || '{"code":"DD","file_kind":"docx"}',
      jsonb_build_object('file_sha256',repeat('c',64),'file_size',0,'storage_path','bad.docx'));
    raise exception 'invalid create';
  exception when check_violation then null; end;
  assert not exists (select from public.doc_templates where code='DD');
  result := public.save_template_draft(v,1,m,meta,null);
  -- Another editor renamed AA and a different template took its code.
  perform public.create_template_draft(gen_random_uuid(),m,
    meta || '{"code":"AA","file_kind":"docx"}',
    jsonb_build_object('file_sha256',repeat('c',64),'file_size',1,'storage_path','reuse.docx'));
  begin
    perform public.archive_template('22222222-2222-2222-2222-222222222222',v,1);
    raise exception 'stale archive accepted';
  exception when sqlstate 'PT412' then null; end;
  begin
    perform public.archive_template((select id from public.doc_templates where code='AA'),v,2);
    raise exception 'wrong template archived';
  exception when sqlstate 'PT412' then null; end;
  assert not exists (select from public.doc_templates where archived);
  assert result->'version'->>'revision' = '2' and result->'template'->>'code' = 'AB';
  begin
    perform public.save_template_draft(v,1,m,meta || '{"code":"BB"}',null);
    raise exception 'stale save accepted';
  exception when sqlstate 'PT412' then null; end;
  begin
    perform public.publish_template_version(v,1);
    raise exception 'stale publish accepted';
  exception when sqlstate 'PT412' then null; end;
  begin
    perform public.save_template_draft(v,2,m,meta || '{"code":"BB"}', '{"file_size":-1,"storage_path":"x","file_sha256":"bad"}');
    raise exception 'invalid file accepted';
  exception when check_violation then null; end;
  assert (select code='AB' and current_version is null from public.doc_templates where code='AB');
  assert (select revision=2 and status='draft' from public.doc_template_versions where id=v);
  begin
    update public.doc_templates set code='BB';
    raise exception 'direct metadata update';
  exception when insufficient_privilege then null; end;
  begin
    update public.doc_template_versions set status='published' where id=v;
    raise exception 'direct publish';
  exception when insufficient_privilege then null; end;
  assert to_regprocedure('public.publish_template_version(uuid)') is null;
  assert not has_function_privilege('anon','public.publish_template_version(uuid,integer)','execute');
  assert not has_function_privilege('anon','public.save_template_draft(uuid,integer,jsonb,jsonb,jsonb)','execute');
  perform public.save_template_draft(v,2,m || '{"replacementChecks":[{"status":"missing"}]}',null,null);
  begin
    perform public.publish_template_version(v,3);
    raise exception 'pending published';
  exception when invalid_parameter_value then null; end;
  perform public.save_template_draft(v,3,m || '{"replacementChecks":[]}',null,null);
  assert public.publish_template_version(v,4)=1;
  begin
    perform public.publish_template_version(v,4);
    raise exception 'published twice';
  exception when sqlstate 'PT412' then null; end;
  assert (select current_version=1 from public.doc_templates where code='AB');
  begin
    perform public.save_template_draft(v,4,m,meta,null);
    raise exception 'published edit';
  exception when sqlstate 'PT412' then null; end;
end $$;
-- An editor may clone a published version, but not bypass the revision grant.
insert into public.doc_template_versions(template_id,version,status,file_sha256,file_size,storage_path,field_map)
select template_id,2,'draft',file_sha256,file_size,storage_path,field_map
  from public.doc_template_versions where id='33333333-3333-3333-3333-333333333333' returning *;
do $$ declare d uuid; begin
  select id into strict d from public.doc_template_versions where template_id='22222222-2222-2222-2222-222222222222' and version=2;
  begin
    insert into public.doc_template_versions(template_id,version,status,file_sha256,file_size,storage_path)
    select template_id,3,'draft',file_sha256,file_size,storage_path from public.doc_template_versions where id=d;
    raise exception 'parallel drafts';
  exception when unique_violation then null; end;
  begin
    update public.doc_templates set archived=true where code='AB';
    raise exception 'direct archive';
  exception when insufficient_privilege then null; end;
  assert not has_column_privilege('authenticated','public.doc_templates','archived','UPDATE');
  assert not has_function_privilege('anon','public.archive_template(uuid,uuid,integer)','execute');
  begin
    perform public.archive_template('22222222-2222-2222-2222-222222222222','33333333-3333-3333-3333-333333333333',4);
    raise exception 'published version used instead of open draft';
  exception when sqlstate 'PT412' then null; end;
  perform public.archive_template('22222222-2222-2222-2222-222222222222',d,1);
  assert (select archived from public.doc_templates where code='AB');
  begin
    perform public.publish_template_version(d,1);
    raise exception 'archive bypass';
  exception when sqlstate 'PT412' then null; end;
  assert (select status='draft' from public.doc_template_versions where id=d);
  assert public.publish_template_version((select id from public.doc_template_versions where storage_path='new.docx'),1)=1;
  assert (select count(*)=4 from storage.objects), 'editor cannot inspect uploads';
end $$;
reset role;
update public.app_users set is_admin=false;
set role authenticated;
do $$ begin
  assert (select array_agg(name order by name) from storage.objects) = array['new.docx'],
    'reader saw an unlinked upload, draft, archived object or wrong bucket';
  begin
    perform public.save_template_draft(null,1,'{}',null,null);
    raise exception 'non-editor';
  exception when insufficient_privilege then null; end;
  begin
    perform public.archive_template(null,null,1);
    raise exception 'non-editor archive';
  exception when insufficient_privilege then null; end;
  begin
    perform public.publish_template_version(null,1);
    raise exception 'non-editor';
  exception when insufficient_privilege then null; end;
end $$;
reset role;