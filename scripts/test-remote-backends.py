"""Run a shared Store Facade SPARQL contract against separate backend servers."""

from argparse import ArgumentParser
from contextlib import contextmanager
from dataclasses import dataclass
from http import HTTPStatus
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import time
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, urlopen
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests" / "remote"
JSON_RESULTS = "application/sparql-results+json"
GRAPH_RESULTS = "application/n-triples"
STORE_IRI = "https://example.org/stores/test"
TRIPLE = b"<https://example.org/alice> <https://example.org/type> <https://example.org/Person> ."


@dataclass(frozen=True)
class Backend:
    port: str
    query_path: str
    data_path: str | None
    default: bool = True


BACKENDS = {
    "oxigraph": Backend("7878", "/query", "/store"),
    "oxilite": Backend("7879", "/query", "/store", default=False),
    "fuseki": Backend("3030", "/test/query", "/test/data"),
    "rdf4j": Backend(
        "8080", "/rdf4j-server/repositories/test",
        "/rdf4j-server/repositories/test/statements",
    ),
    "rdflib": Backend("8000", "/query", None),
}


def request(url, *, method="GET", data=None, content_type=None, accept=None, store_iri=None):
    headers = {}
    if content_type is not None:
        headers["Content-Type"] = content_type
    if accept is not None:
        headers["Accept"] = accept
    if store_iri is not None:
        headers["Store-Iri"] = store_iri
    # Each test result should be small. A limit also catches unbounded error bodies.
    request = Request(url, data=data, method=method, headers=headers)
    try:
        response = urlopen(request, timeout=5)
    except HTTPError as error:
        response = error
    with response:
        body = response.read(65537)
        if len(body) > 65536:
            raise RuntimeError(f"{url} exceeded the 64 KiB fixture response limit")
        return response.status, response.headers.get_content_type(), body


def post_query(url, statement, *, accept=JSON_RESULTS, store_iri=None):
    return request(
        url, method="POST", data=statement.encode("utf-8"),
        content_type="application/sparql-query", accept=accept, store_iri=store_iri,
    )


def expect(response, status, media_type=None):
    actual_status, actual_media_type, body = response
    if actual_status != status or (media_type is not None and actual_media_type != media_type):
        raise RuntimeError(
            f"expected {status} {media_type}, got {actual_status} {actual_media_type}: {body!r}"
        )
    return body


def boot_backend(name, backend, address):
    origin = f"http://{address}"
    endpoint = origin + backend.query_path
    deadline = time.monotonic() + 60
    last_error = None
    while time.monotonic() < deadline:
        try:
            if name == "rdf4j":
                # The server can answer repository listings before this test repository exists.
                response = request(origin + "/rdf4j-server/repositories", accept=JSON_RESULTS)
            else:
                response = post_query(endpoint, "ASK {}")
            expect(response, HTTPStatus.OK, JSON_RESULTS)
            break
        except (OSError, URLError, RuntimeError) as error:
            last_error = error
            time.sleep(0.25)
    else:
        raise RuntimeError(f"{name} did not become ready at {endpoint}") from last_error

    if name == "rdf4j":
        response = request(
            endpoint, method="PUT", content_type="text/turtle",
            data=(FIXTURES / "rdf4j-repository.ttl").read_bytes(),
        )
        expect(response, HTTPStatus.NO_CONTENT)
    if backend.data_path is not None:
        response = request(
            origin + backend.data_path, method="POST", content_type="application/n-quads",
            data=(FIXTURES / "seed.nq").read_bytes(),
        )
        expected_status = HTTPStatus.OK if name == "fuseki" else HTTPStatus.NO_CONTENT
        expect(response, expected_status)
    return endpoint


def assert_results(query):
    statements = [
        ("ASK { <https://example.org/alice> <https://example.org/name> ?name }", True),
        ("ASK { <https://example.org/missing> <https://example.org/name> ?name }", False),
    ]
    for statement, expected in statements:
        result = json.loads(expect(query(statement, JSON_RESULTS), HTTPStatus.OK, JSON_RESULTS))
        if result.get("boolean") is not expected:
            raise RuntimeError(f"{statement} returned {result!r}, expected {expected}")

    statement = """
        SELECT ?name ?rank ?missing WHERE {
            <https://example.org/alice> <https://example.org/name> ?name ;
                                       <https://example.org/rank> ?rank .
            OPTIONAL { <https://example.org/alice> <https://example.org/missing> ?missing }
        }
    """
    expected = [{
        "name": {"type": "literal", "value": "Alícia", "xml:lang": "pt"},
        "rank": {
            "type": "literal", "value": "7",
            "datatype": "http://www.w3.org/2001/XMLSchema#integer",
        },
    }]
    assert_select(query, statement, ["name", "rank", "missing"], expected)
    assert_select(
        query,
        "SELECT ?name WHERE { GRAPH <https://example.org/team> { ?s <https://example.org/name> ?name } }",
        ["name"],
        [{"name": {"type": "literal", "value": "Bob", "xml:lang": "en"}}],
    )

    statement = """
        CONSTRUCT { ?s <https://example.org/type> <https://example.org/Person> }
        WHERE { ?s <https://example.org/rank> 7 }
    """
    result = expect(query(statement, GRAPH_RESULTS), HTTPStatus.OK, GRAPH_RESULTS)
    if result.split() != TRIPLE.split():
        raise RuntimeError(f"CONSTRUCT returned {result!r}, expected {TRIPLE!r}")


def assert_select(query, statement, variables, bindings):
    result = json.loads(expect(query(statement, JSON_RESULTS), HTTPStatus.OK, JSON_RESULTS))
    if result["head"]["vars"] != variables or result["results"]["bindings"] != bindings:
        raise RuntimeError(
            f"SELECT returned {result!r}, expected variables {variables!r} and bindings {bindings!r}"
        )


@contextmanager
def run_facade(executable, endpoint):
    with TemporaryDirectory(prefix="store-facade-remote-") as directory:
        path = Path(directory)
        config = path / "stores.toml"
        # JSON quoting of these ASCII URI strings is valid TOML basic-string syntax.
        config.write_text(
            'listen = "127.0.0.1:0"\n\n'
            '[[stores]]\n'
            f'store = "{STORE_IRI}"\n'
            'slug = "test"\n'
            'implementation = "sparql-http"\n'
            'labels = [{ language = "en", text = "Test" }]\n'
            f'config.endpoint = {json.dumps(endpoint)}\n',
            encoding="utf-8",
        )
        log = path / "service.log"
        with log.open("wb") as output:
            process = subprocess.Popen(
                [str(executable), str(config)], stdout=output, stderr=subprocess.STDOUT,
            )
            try:
                yield service_address(process, log)
            except Exception:
                with log.open("rb") as report:
                    print(report.read(65536).decode("utf-8", errors="replace"), flush=True)
                raise
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)


def service_address(process, log):
    deadline = time.monotonic() + 15
    while process.poll() is None and time.monotonic() < deadline:
        with log.open("rb") as report:
            contents = report.read(65536)
        match = re.search(rb"(?m)^Listening on (127\.0\.0\.1:[0-9]+)\r?$", contents)
        if match is not None:
            return f"http://{match[1].decode('ascii')}"
        time.sleep(0.05)
    raise RuntimeError("store-facade did not announce its listening address")


def test_facade(executable, endpoint):
    with run_facade(executable, endpoint) as origin:
        description = expect(
            request(origin + "/store/test/description", accept="text/turtle"),
            HTTPStatus.OK, "text/turtle",
        )
        assert_results(
            lambda statement, accept: post_query(
                origin + "/query", statement, accept=accept, store_iri=STORE_IRI,
            )
        )
        query_path = origin + "/store/test/sparql/query"
        form = urlencode({
            "query": 'ASK { <https://example.org/alice> <https://example.org/name> "Alícia"@pt }',
        })
        cases = [
            ("GET", request(f"{query_path}?{form}", accept=JSON_RESULTS)),
            ("form POST", request(
                query_path, method="POST", data=form.encode("ascii"),
                content_type="application/x-www-form-urlencoded", accept=JSON_RESULTS,
            )),
        ]
        for method, response in cases:
            if json.loads(expect(response, HTTPStatus.OK, JSON_RESULTS)).get("boolean") is not True:
                raise RuntimeError(f"{method} ASK did not return true")
        failure = post_query(origin + "/store/test/sparql/query", "NOT A QUERY")
        problem = json.loads(expect(failure, HTTPStatus.BAD_REQUEST, "application/problem+json"))
        if problem.get("code") != "invalid-query":
            raise RuntimeError(f"invalid SPARQL response did not carry invalid-query: {problem!r}")
        return description


def main():
    parser = ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--facade", type=Path, help="Path to the default store-facade executable")
    mode.add_argument("--backends-only", action="store_true", help="Check fixture servers without a facade")
    parser.add_argument("--backend", choices=BACKENDS, action="append", help="Select an engine (default: Oxigraph, Fuseki, RDF4J and RDFLib)")
    parser.add_argument(
        "--description-output", type=Path,
        help="Write the facade's Turtle descriptions to an existing directory",
    )
    args = parser.parse_args()
    if args.description_output is not None and args.facade is None:
        parser.error("--description-output requires --facade")
    executable = args.facade.resolve(strict=True) if args.facade is not None else None
    selected = (
        list(dict.fromkeys(args.backend))
        if args.backend is not None
        else [name for name, backend in BACKENDS.items() if backend.default]
    )
    compose = [
        "docker", "compose", "--project-name", f"store-facade-test-{uuid4().hex}",
        "--file", str(FIXTURES / "compose.yaml"),
    ]
    try:
        subprocess.run(
            [*compose, "up", "--build", "--detach", *selected], check=True, timeout=600,
        )
        for name in selected:
            backend = BACKENDS[name]
            address = subprocess.check_output(
                [*compose, "port", name, backend.port], text=True, timeout=15,
            ).strip()
            endpoint = boot_backend(name, backend, address)
            assert_results(lambda statement, accept: post_query(endpoint, statement, accept=accept))
            print(f"{name}: direct SPARQL contract passed", flush=True)
            if executable is not None:
                description = test_facade(executable, endpoint)
                if args.description_output is not None:
                    (args.description_output / f"{name}.ttl").write_bytes(description)
                print(f"{name}: Store Facade SPARQL contract passed", flush=True)
    except Exception:
        subprocess.run([*compose, "logs", "--tail", "60", *selected], check=False, timeout=30)
        raise
    finally:
        subprocess.run(
            [*compose, "down", "--volumes", "--remove-orphans", "--rmi", "local"],
            check=True, timeout=90,
        )


if __name__ == "__main__":
    main()
