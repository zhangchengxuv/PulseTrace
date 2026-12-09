
  WITH source AS (
   SELECT session,minute,player,identity,title,artist,played_ms
     FROM music_minutes
    WHERE minute>=:from AND minute<:to AND NOT(session=:session AND minute>=:music_floor)
      AND played_ms>0 AND (:player='all' OR player=:player)
   UNION ALL
   SELECT :session,value->>'minute',value->>'player',value->>'key',
          value->>'title',value->>'artist',value->>'played_ms'
     FROM json_each(:live_music)
    WHERE value->>'played_ms'>0 AND (:player='all' OR value->>'player'=:player)
  ), identities AS (
   SELECT session,minute,CASE WHEN :merge THEN '' ELSE player END AS source_player,
          CASE WHEN :artists THEN COALESCE(
                CASE WHEN json_valid(identity) THEN NULLIF(identity->>'$[1]','') END,lower(trim(artist)))
               ELSE identity END AS item,
          title,artist,played_ms
     FROM source
  ), listening AS MATERIALIZED (
   SELECT session,minute,source_player,item,MAX(title) AS title,MAX(artist) AS artist,
          MIN(60000,SUM(played_ms)) AS duration
     FROM identities WHERE item IS NOT NULL AND item<>''
    GROUP BY session,minute,source_player,item
  ), totals AS MATERIALIZED (
   SELECT source_player,item,MAX(title) AS title,MAX(artist) AS artist,SUM(duration) AS duration
     FROM listening GROUP BY source_player,item
  ), top_music AS MATERIALIZED (
   SELECT * FROM totals ORDER BY duration DESC,source_player,item LIMIT 5
  ), listening_minutes AS (
   SELECT DISTINCT session,minute FROM listening
  ), input AS (
   SELECT l.session,l.minute,
          MIN(60000,SUM(CASE WHEN c.module='coverage' AND c.metric='observed_ms' THEN c.value ELSE 0 END)) AS covered,
          SUM(CASE WHEN c.module='keyboard' THEN c.value ELSE 0 END) AS presses
     FROM listening_minutes l CROSS JOIN counts c
    WHERE c.session=l.session AND c.minute=l.minute AND c.module IN ('coverage','keyboard')
      AND NOT(c.session=:session AND c.minute>=:input_floor)
    GROUP BY l.session,l.minute
   UNION ALL
   SELECT :session,value->>0,value->>2,value->>1 FROM json_each(:live_input)
  ), matched_input AS (
   SELECT l.source_player,l.item,SUM(1.0*l.duration*i.covered/60000) AS observed_ms,
          SUM(1.0*i.presses*l.duration/60000) AS estimated_presses
     FROM input i JOIN listening l ON l.session=i.session AND l.minute=i.minute
    WHERE i.covered>0 GROUP BY l.source_player,l.item HAVING observed_ms>=300000
  ), top_input AS (
   SELECT t.*,m.observed_ms,60000.0*m.estimated_presses/m.observed_ms AS kpm
     FROM matched_input m JOIN totals t USING(source_player,item)
    ORDER BY kpm DESC,m.observed_ms DESC,t.source_player,t.item LIMIT 8
  ), top_minutes AS MATERIALIZED (
   SELECT l.* FROM top_music t JOIN listening l USING(source_player,item)
  ), live_apps AS (
   SELECT value->>'minute' AS minute,value->>'key' AS identity,value->>'name' AS name,
          value->>'foreground_ms' AS foreground_ms FROM json_each(:live_usage)
  ), matched_apps AS (
   SELECT l.source_player,l.item,u.identity AS app,u.name,1.0*l.duration*u.foreground_ms/60000 AS overlap
     FROM top_minutes l CROSS JOIN app_usage u
    WHERE u.session=l.session AND u.minute=l.minute AND u.foreground_ms>0
      AND NOT(u.session=:session AND u.minute>=:usage_floor)
   UNION ALL
   SELECT l.source_player,l.item,u.identity,u.name,1.0*l.duration*u.foreground_ms/60000
     FROM live_apps u JOIN top_minutes l ON l.session=:session AND l.minute=u.minute
    WHERE u.foreground_ms>0
  ), app_totals AS MATERIALIZED (
   SELECT source_player,item,app,MAX(name) AS name,SUM(overlap) AS overlap_ms
     FROM matched_apps GROUP BY source_player,item,app
  )
  SELECT 'kpm',source_player,title,artist,duration,observed_ms,kpm,'[]' FROM top_input
  UNION ALL
  SELECT 'apps',source_player,title,artist,duration,0,0,
         (SELECT json_group_array(json_object('name',name,'overlap_ms',overlap_ms))
            FROM (SELECT name,overlap_ms FROM app_totals a
                   WHERE a.source_player=t.source_player AND a.item=t.item
                   ORDER BY overlap_ms DESC,a.app LIMIT 3))
    FROM top_music t
