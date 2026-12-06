FROM eclipse-temurin:21.0.11_10-jre-noble@sha256:b251c6e60516a48d6511a33b9afc2f8b1a427e53a598b16c1f29390c9bf916bd
ADD --checksum=sha256:d28c1eaf703122ee628895a460c20fa4aa60a892f435d403ea8c036f241da1f8 https://repo.maven.apache.org/maven2/org/apache/jena/jena-fuseki-server/5.6.0/jena-fuseki-server-5.6.0.jar /opt/fuseki.jar
ENTRYPOINT ["java", "-Xmx512m", "-jar", "/opt/fuseki.jar", "--mem", "--update", "/test"]
