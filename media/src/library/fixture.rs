//! Same data for the SQLite microbenchmark and the offscreen Qt workload.
use super::*;

impl Library {
    #[doc(hidden)]
    pub fn reference_catalogue(path: &Path) -> Result<Self> {
        std::fs::File::create_new(path)?;
        let library = Library::open(path)?;
        library.db.execute_batch("
            BEGIN;
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<50000)
            INSERT INTO tracks(id,title,artist,key_name,search_text,bpm,first,confidence,energy,frames,rate,analysis_version,search_key,search_bpm)
            SELECT printf('%064x',i),printf('Titre %05d',i),printf('Artiste %03d',i%500),'Am',
            printf('titre %05d artiste %03d am %d',i,i%500,100+i%50),100+i%50,0,1.0,0.5,8640000,48000,1,'am',100+i%50 FROM n;
            INSERT INTO snapshots(track,data,bpm,key_name,tags)
            SELECT id,
            json_object('preparation',json_object('version',0,'bpm',bpm,'first',0,'key','Am',
                'cues',json_array(null,null,null,null,null,null,null,null),'tags',
                json(CASE WHEN rowid%10=0 THEN json_array('soirée') ELSE '[]' END),'loops',
                json_array(null,null,null,null,null,null,null,null),'anchors',json_array(),
                'extrapolate',json('false'),'approved',json('false')),
                'analysis',json_object('rate',rate,'frames',frames,'confidence',confidence,
                    'energy',energy,'first',first,'bpm',bpm,'key','Am','algorithm',1)),
            bpm,key_name,CASE WHEN rowid%10=0 THEN json_array('soirée') ELSE '[]' END FROM tracks;
            INSERT INTO changes(track,snapshot,kind) SELECT track,id,'analysis' FROM snapshots;
            UPDATE tracks SET head=rowid;
            INSERT INTO tag_index(snapshot,tag) SELECT id,'soirée' FROM snapshots WHERE id%10=0;
            INSERT INTO locations(track,path,bytes,modified)
            SELECT id,cast(title AS BLOB),0,0 FROM tracks;
            COMMIT;")?;
        Ok(library)
    }
}
