FROM python:3.13.16-slim-bookworm@sha256:73aa5faee130c60da030e105ec971ccf57473fbd22ce73bd6fc9ba99a40b838d
WORKDIR /app
COPY rdflib-requirements.txt .
RUN python -m pip install --no-cache-dir --require-hashes -r rdflib-requirements.txt
COPY rdflib-server.py seed.nq ./
ENTRYPOINT ["python", "-u", "rdflib-server.py"]
