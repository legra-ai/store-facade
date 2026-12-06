FROM tomcat:9.0.115-jre21-temurin@sha256:bc5ed645834261a8e03ec7377b053753e65a7ce0de514f84e31116331d9a90c7
ADD --checksum=sha256:a53171d8e200e2764706fa216afac94c386fd9eaff5f6b11410648ffc6743d72 https://repo.maven.apache.org/maven2/org/eclipse/rdf4j/rdf4j-http-server/5.2.0/rdf4j-http-server-5.2.0.war /usr/local/tomcat/webapps/rdf4j-server.war
ENV CATALINA_OPTS="-Xmx512m"
