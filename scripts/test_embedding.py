import importlib.util,json,pathlib,struct,tempfile,unittest
spec=importlib.util.spec_from_file_location('embedding',pathlib.Path(__file__).with_name('embedding.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
class Opener:
 def __init__(self,callback):self.callback=callback
 def open(self,request,timeout):return self.callback(request,timeout)
class Encoder:
 def __init__(self):self.calls=[]
 def encode(self,texts,prompt_name):
  self.calls.append((list(texts),prompt_name))
  return [[float('car' in t or 'vehicle' in t),float('cake' in t or 'baking' in t),0.]for t in texts]
class IndexTests(unittest.TestCase):
 def test_default_index_does_not_reuse_legacy_or_bf16_vectors(self):
  with tempfile.TemporaryDirectory() as d:
   root=pathlib.Path(d)
   source=root/'a.py'
   source.write_text('def car(): pass\n')
   cache=root/'vectors.sqlite3'
   calls=[]

   class FixedEncoder:
    def __init__(self, dimensions):
     self.dimensions=dimensions

    def encode(self, texts, prompt_name):
     calls.append(prompt_name)
     return [[1.0]+[0.0]*(self.dimensions-1) for _ in texts]

   bf16_revision='ollama:afeb999480b2a5e48b590fc0583f8cbc7d206b74156feaead3a7840b81719295'
   legacy=m.Index(cache, FixedEncoder(768), revision=bf16_revision)
   legacy.search([str(source)], 'vehicle')
   legacy_rows=legacy.db.execute('SELECT key, vector FROM vectors').fetchall()
   legacy.close()
   self.assertEqual(len(legacy_rows), 1)
   self.assertEqual(len(legacy_rows[0][1]), 768*4)
   bf16=m.Index(cache, FixedEncoder(256), revision=bf16_revision+':dimensions=256')
   bf16.search([str(source)], 'vehicle')
   bf16_rows=dict(bf16.db.execute('SELECT key, vector FROM vectors'))
   bf16.close()
   self.assertEqual(len(bf16_rows), 2)
   calls.clear()

   index=m.Index(cache, FixedEncoder(256))
   try:
    self.assertEqual(index.search([str(source)], 'vehicle')[0]['text'], 'def car(): pass')
    self.assertEqual(calls, ['Document', 'CodeRetrieval'])
    rows=dict(index.db.execute('SELECT key, vector FROM vectors'))
    for key, vector in bf16_rows.items():
     self.assertEqual(rows.pop(key), vector)
    self.assertEqual(list(rows.values()), [struct.pack('<256f', 1.0, *([0.0]*255))])
    index.search([str(source)], 'car')
    self.assertEqual(calls, ['Document', 'CodeRetrieval', 'CodeRetrieval'])
   finally:
    index.close()

 def test_semantic_discovery_cache_change_and_source_scope(self):
  with tempfile.TemporaryDirectory()as d:
   root=pathlib.Path(d);a=root/'a.rs';b=root/'b.py';a.write_text('fn car() {}\n');b.write_text('def cake(): pass\n');enc=Encoder();index=m.Index(root/'cache.sqlite',enc,'test-revision')
   hits=index.search([str(a),str(b)],'vehicle');self.assertEqual(hits[0]['path'],str(a));self.assertEqual(hits[0]['text'],'fn car() {}')
   docs=sum(len(t)for t,p in enc.calls if p=='Document');index.search([str(a),str(b)],'baking');self.assertEqual(sum(len(t)for t,p in enc.calls if p=='Document'),docs)
   a.write_text('fn cake() {}\n');index.search([str(a),str(b)],'vehicle');self.assertEqual(sum(len(t)for t,p in enc.calls if p=='Document'),docs+1)
   self.assertEqual({h['path']for h in index.search([str(b)],'baking')},{str(b)})
   self.assertTrue(all(p in ['Document','CodeRetrieval'] for _,p in enc.calls))
 def test_symlinks_binary_oversized_and_invalid_utf8_are_not_indexed(self):
  with tempfile.TemporaryDirectory()as d:
   r=pathlib.Path(d);a=r/'a.rs';a.write_bytes(b'\xff');b=r/'b.rs';b.write_bytes(b'x\0y');c=r/'c.rs';c.write_text('fn car() {}');s=r/'s.rs';s.symlink_to(c)
   idx=m.Index(r/'cache.sqlite',Encoder(),'test-revision')
   self.assertEqual(idx.search([str(a),str(b),str(s)],'vehicle'),[])
   c.write_bytes(b'x'*(m.MAX_SOURCE+1));self.assertEqual(idx.search([str(c)],'vehicle'),[])
 def test_windows_cover_tail_and_separate_cache_revision(self):
  with tempfile.TemporaryDirectory()as d:
   r=pathlib.Path(d);a=r/'a.py';a.write_text('\n'.join(['# blank']*190+['def car(): pass']))
   enc=Encoder();m.Index(r/'db',enc,'rev1').search([str(a)],'vehicle');n=len(enc.calls)
   hits=m.Index(r/'db',enc,'rev2').search([str(a)],'vehicle');self.assertEqual(hits[0]['text'],'def car(): pass');self.assertGreater(len(enc.calls),n+1)
 def test_corrupt_cached_vector_is_rejected(self):
  with tempfile.TemporaryDirectory()as d:
   root=pathlib.Path(d);source=root/'a.py';source.write_text('def car(): pass')
   index=m.Index(root/'cache.sqlite',Encoder(),'test-revision');index.search([str(source)],'vehicle')
   index.db.execute('UPDATE vectors SET vector=?',(b'\0'*8,));index.db.commit()
   with self.assertRaisesRegex(ValueError,'invalid embedding dimensions'):
    index.search([str(source)],'vehicle')
   index.close()
class OllamaEncoderTests(unittest.TestCase):
 def test_rejects_non_local_api_url(self):
  with self.assertRaisesRegex(ValueError,'must be local'):
   m.OllamaEncoder('https://example.com')
 def test_empty_candidate_set_does_not_start_model(self):
  with tempfile.TemporaryDirectory()as d:
   def fail(request,timeout):raise AssertionError('model must stay unloaded')
   index=m.Index(pathlib.Path(d)/'cache.sqlite',m.OllamaEncoder(opener=Opener(fail)))
   self.assertEqual(index.search([],'anything'),[])
   index.close()
 def test_is_lazy_and_uses_pinned_model_prompts_and_five_minute_keepalive(self):
  calls=[]
  model='embeddinggemma-2:270m-q8_0-text'
  digest='c21dd30c1e38444d3b4faa091407b6fa97221447b4965d74931d43d7f09bbbfd'
  class Response:
   def __init__(self,value):self.value=json.dumps(value).encode()
   def __enter__(self):return self
   def __exit__(self,*args):pass
   def read(self,size=-1):return self.value if size<0 else self.value[:size]
  def open_url(request,timeout):
   calls.append((request,timeout))
   if request.full_url.endswith('/api/tags'):
    return Response({'models':[{'name':model,'digest':digest}]})
   payload=json.loads(request.data)
   return Response({'model':model,'embeddings':[[1.0]+[0.0]*(m.DIMENSION-1) for _ in payload['input']],'load_duration':123 if len(calls)==2 else 0,'total_duration':456})
  encoder=m.OllamaEncoder('http://127.0.0.1:11434',Opener(open_url))
  self.assertEqual(calls,[])
  vectors=encoder.encode(['example.py\ndef car(): pass'],'Document')
  encoder.encode(['car engine'],'CodeRetrieval')
  self.assertEqual(len(vectors[0]),256);self.assertEqual(vectors[0][0],1.0)
  self.assertEqual([r.full_url for r,_ in calls],['http://127.0.0.1:11434/api/tags','http://127.0.0.1:11434/api/embed','http://127.0.0.1:11434/api/embed'])
  request=calls[1][0];payload=json.loads(request.data)
  self.assertEqual(payload['model'],model);self.assertEqual(payload['keep_alive'],'5m')
  self.assertEqual(payload['dimensions'],256)
  self.assertEqual(payload['input'],['title: none | text: example.py\ndef car(): pass'])
  query_payload=json.loads(calls[2][0].data)
  self.assertEqual(query_payload['input'],['task: code retrieval | query: car engine'])
  self.assertEqual(query_payload['dimensions'],256)
  self.assertEqual(encoder.stats['load_duration_ns'],123)
 def test_rejects_a_different_local_model_digest(self):
  class Response:
   def __enter__(self):return self
   def __exit__(self,*args):pass
   def read(self,size=-1):
    value=json.dumps({'models':[{'name':m.OLLAMA_MODEL,'digest':'wrong'}]}).encode()
    return value if size<0 else value[:size]
  encoder=m.OllamaEncoder('http://127.0.0.1:11434',Opener(lambda request,timeout:Response()))
  with self.assertRaisesRegex(ValueError,'pinned Ollama model'):
   encoder.encode(['x'],'CodeRetrieval')
 def test_rejects_legacy_768_dimension_response(self):
  class Response:
   def __enter__(self):return self
   def __exit__(self,*args):pass
   def read(self,size=-1):
    value=json.dumps({'model':m.OLLAMA_MODEL,'embeddings':[[1.0]*768]}).encode()
    return value if size<0 else value[:size]
  encoder=m.OllamaEncoder('http://127.0.0.1:11434',Opener(lambda request,timeout:Response()))
  encoder.verified=True
  with self.assertRaisesRegex(ValueError,'256'):
   encoder.encode(['x'],'CodeRetrieval')
if __name__=='__main__':unittest.main()
