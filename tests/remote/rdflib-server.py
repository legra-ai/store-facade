"""A local SPARQL Protocol fixture server backed by RDFLib."""

from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, HTTPServer

from rdflib import Dataset
from pyparsing import ParseException


class Handler(BaseHTTPRequestHandler):
    dataset = Dataset()
    dataset.parse("seed.nq", format="nquads")

    def do_POST(self):
        media_type = self.headers.get_content_type()
        try:
            content_length = int(self.headers.get("Content-Length", "0"))
            if not 0 < content_length <= 64 * 1024:
                self.send_error(HTTPStatus.BAD_REQUEST, "Invalid entity size")
                return
            statement = self.rfile.read(content_length).decode("utf-8")
        except ValueError:
            self.send_error(HTTPStatus.BAD_REQUEST, "Invalid request entity")
            return
        if self.path == "/query" and media_type == "application/sparql-query":
            try:
                result = self.dataset.query(statement)
            except ParseException:
                self.send_error(HTTPStatus.BAD_REQUEST, "Invalid SPARQL query")
                return
            if result.type in {"ASK", "SELECT"}:
                self.send_result("application/sparql-results+json", result.serialize(format="json"))
            else:
                self.send_result("application/n-triples", result.serialize(format="nt"))
        else:
            self.send_error(HTTPStatus.NOT_FOUND)

    def send_result(self, media_type, body):
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", media_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    with HTTPServer(("0.0.0.0", 8000), Handler) as server:
        server.serve_forever()
